//! The AI panel's conversation state machine, UI-agnostic (port of the
//! request / tool-round logic of `AiAssistantPanel`: `send_current`,
//! `_send_query`, `_on_ok`, `_apply_tool_batch`, `_continue_with_messages`,
//! `_on_err`, `_on_cancelled`, `_use_template`, `clear_conversation`).
//!
//! The host (egui panel or a test driver) runs each [`Effect::Request`] on a
//! worker thread, executes [`Effect::ExecuteTools`] against the viewer, and
//! feeds the outcome back through [`Session::on_ok`] / [`Session::on_err`] /
//! [`Session::on_cancelled`] / [`Session::apply_tool_results`].
use super::client::{ChatRequest, ChatTurn};
use super::prompt::{self, with_language_reminder, AiContext};
use super::settings::{self, AiSettingsMap};
use super::tools;
use super::ui_model::{self, CostMeter, Entry, ToolCard};
use super::evidence::{self, EvidenceTracker};
use super::{get_str, prompt_text, template_by_id};
use crate::compare::pyfmt::{lower, strip};
use indexmap::IndexMap;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Instant;

/// `_NB_CONTEXT_SEP`: the Notebook digest follows the question after this
/// separator in the *sent* message only (never the input box / user bubble).
pub const NB_CONTEXT_SEP: &str = "\n\n---\nInvestigation context (this is exactly what is shared):\n\n";
/// `NB_PROPOSAL_REPLY_TOKENS`: reply budget floor while collaborating so a
/// full `btf-viewer-nb-proposal` JSON fits.
pub const NB_PROPOSAL_REPLY_TOKENS: i64 = 4096;

static NB_FENCE_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?i)```(?:json)?\s*([\s\S]*?)```").unwrap());

/// Host state the session reads when it builds a request.
#[derive(Clone, Debug, Default)]
pub struct HostState {
    /// The `[ai]` settings section (`_ai_read_settings`).
    pub cfg: AiSettingsMap,
    /// Placed timeline cursors (ns).
    pub cursors: Vec<f64>,
    /// Number of loaded trace tabs.
    pub loaded_tabs: usize,
    /// Trace has more than one core.
    pub multi_core: bool,
}

/// The parts above the conversation that are to be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guide {
    /// The "Start Investigation" button.
    pub start: bool,
    /// The issue card, or nothing.
    pub issue: String,
    /// The reminder to verify.
    pub verify: bool,
    /// The "not measured" banner.
    pub estimate: bool,
}

impl HostState {
    pub fn language(&self) -> String {
        let l = self.cfg.get("response_language").cloned().unwrap_or_default();
        if l.is_empty() { super::spec_str("default_language").to_string() } else { l }
    }
    pub fn context_mode(&self) -> &'static str {
        prompt::normalize_context_mode(self.cfg.get("context_mode").map(String::as_str).unwrap_or(""))
    }
    /// The findings the user saved as knowledge.
    fn knowledge(&self) -> Vec<Value> {
        evidence::knowledge::parse(self.cfg.get("user_historical_knowledge").map(String::as_str).unwrap_or(""))
    }
    fn flag(&self, key: &str) -> bool {
        settings::parse_flag(self.cfg.get(key).map(String::as_str).unwrap_or(""))
    }
}

/// What the host must do next.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    None,
    /// Run one chat round (worker thread) and report back.
    Request(Box<ChatRequestPlan>),
    /// Execute these validated viewer tools, then call `apply_tool_results`.
    ExecuteTools { batch_id: String, tools: Vec<ToolCard> },
    /// Trace Compare needs two loaded tabs and the compare context (host-side).
    RunCompare { prompt: String },
}

/// `_run_compare_template`'s outcome.
pub enum CompareStart {
    Effect(Effect),
    /// 3+ tabs and no pair: show `_AiComparePickDialog`.
    Pick,
}

/// A request plus the status line shown while it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatRequestPlan {
    pub messages: Vec<Value>,
    pub tools: Vec<Value>,
    pub max_tokens: Option<i64>,
    pub active: settings::ActiveSettings,
    pub response_language: String,
    pub log_mcp: bool,
}

impl ChatRequestPlan {
    pub fn to_request(&self) -> ChatRequest {
        let mut r = ChatRequest::from_settings(&self.active);
        r.messages = self.messages.clone();
        r.tools = self.tools.clone();
        r.max_tokens = self.max_tokens;
        r.response_language = self.response_language.clone();
        r.log_mcp = self.log_mcp;
        r
    }
}

#[derive(Clone, Debug, Default)]
struct Batch {
    tools: Vec<ToolCard>,
}

#[derive(Default)]
pub struct Session {
    pub entries: Vec<Entry>,
    pub chat_messages: Vec<Value>,
    pub input: String,
    pub busy: bool,
    pub status: String,
    pub status_is_error: bool,
    pub cost: CostMeter,
    pub investigation_plan: Option<Value>,
    pub active_template_id: String,
    pub recent_templates: Vec<String>,
    pub template_usage: IndexMap<String, i64>,
    /// Set after an HTTP 401/403 / missing key so the sign-in CTA shows.
    pub auth_forced: bool,
    /// Evidence & Validation layer (`_evidence_payload`, `_interpreted_query`,
    /// the "evidence" log entry).
    pub evidence: EvidenceTracker,
    /// `evidence.sync_seq` the log's "evidence" entry was built from.
    evidence_seq: u64,
    /// `_open_ev_folds` / `_closed_ev_folds`: Evidence fold ids the user
    /// opened / closed (plus `EVIDENCE_SUBFOLDS_ALL`).
    pub open_ev_folds: std::collections::HashSet<String>,
    pub closed_ev_folds: std::collections::HashSet<String>,
    tool_round: usize,
    pending_batches: IndexMap<String, Batch>,
    batch_seq: usize,
    cost_started: Option<Instant>,
    skip_interpret: bool,
    last_failed_query: String,
    last_request_context: Option<Value>,
    last_analysis_findings: Vec<Value>,
    /// `_nb_collab` (a `collaborate_header()` dict) / `_nb_collab_digest`:
    /// the Investigation Notebook collaboration banner. Survives `clear`.
    pub nb_collab: Option<Value>,
    pub nb_collab_digest: String,
    /// `_pending_nb_context`: digest folded into the next sent query.
    pending_nb_context: String,
    /// A `btf-viewer-nb-proposal/*` object parsed from the final reply while
    /// collaborating (`_maybe_emit_notebook_proposal` → proposal sink).
    pub nb_proposal_out: Option<Value>,
    /// The final reply text while collaborating (`_notify_notebook_reply`).
    pub nb_reply_out: Option<String>,
}

impl Session {
    pub fn new(cfg: &AiSettingsMap) -> Self {
        let mut s = Session::default();
        s.recent_templates = ui_model::parse_recent(cfg.get("recent_templates").map(String::as_str).unwrap_or(""));
        s.template_usage = ui_model::parse_usage(cfg.get("template_usage").map(String::as_str).unwrap_or(""));
        s
    }

    /// `_set_status(msg, error=)`.
    pub fn set_status(&mut self, msg: &str, error: bool) {
        self.status_is_error = error;
        self.status = ui_model::status_cue_text(msg, if error { "error" } else { "info" });
    }

    fn append(&mut self, e: Entry) {
        self.entries.push(e);
    }

    /// `_sync_evidence_log_entry`'s log side: whenever the tracker re-rendered
    /// the evidence markdown, drop the old "evidence" entry and append the new
    /// one at the end.
    fn sync_evidence_entry(&mut self) {
        if self.evidence.sync_seq == self.evidence_seq {
            return;
        }
        self.evidence_seq = self.evidence.sync_seq;
        if let Some(md) = self.evidence.evidence_md.clone() {
            // Default fold state for the new text: `open` folds start open.
            let default_closed: std::collections::HashSet<String> =
                evidence::evidence_panel_default_closed_fold_ids(&md).into_iter().collect();
            self.open_ev_folds.remove(evidence::EVIDENCE_SUBFOLDS_ALL);
            for fid in evidence::evidence_panel_inner_fold_ids(&md) {
                if default_closed.contains(&fid) {
                    self.closed_ev_folds.insert(fid);
                } else {
                    self.closed_ev_folds.remove(&fid);
                }
            }
            self.entries.retain(|e| e.role != "evidence");
            self.append(Entry::new("evidence", &md));
        }
    }

    /// `btffold:open|close/ID` (`EVIDENCE_SUBFOLDS_ALL` = every inner fold).
    pub fn toggle_ev_fold(&mut self, open: bool, fold_id: &str) {
        if fold_id == evidence::EVIDENCE_SUBFOLDS_ALL {
            let inner = self.evidence.evidence_md.as_deref().map(evidence::evidence_panel_inner_fold_ids).unwrap_or_default();
            if open {
                self.open_ev_folds.insert(fold_id.to_string());
                for f in inner {
                    self.closed_ev_folds.remove(&f);
                }
            } else {
                self.open_ev_folds.remove(fold_id);
                for f in inner {
                    self.closed_ev_folds.insert(f);
                }
            }
        } else if open {
            self.open_ev_folds.insert(fold_id.to_string());
            self.closed_ev_folds.remove(fold_id);
            self.open_ev_folds.remove(evidence::EVIDENCE_SUBFOLDS_ALL);
        } else {
            self.open_ev_folds.remove(fold_id);
            self.closed_ev_folds.insert(fold_id.to_string());
            self.open_ev_folds.remove(evidence::EVIDENCE_SUBFOLDS_ALL);
        }
    }

    /// `_evidence_subfolds_expanded`.
    pub fn ev_subfolds_expanded(&self) -> bool {
        self.open_ev_folds.contains(evidence::EVIDENCE_SUBFOLDS_ALL)
    }

    /// `btfnext:run/N` → `_run_generated_next_step(N)`; `btfnext:text/N` →
    /// `_run_prose_nextstep(N)`: send the step's prompt (no template / MRU).
    pub fn run_next_step(&mut self, action: &str, index: usize, host: &HostState, ctx: &AiContext) -> Effect {
        if self.busy {
            return Effect::None;
        }
        let payload = self.evidence.payload.clone().unwrap_or(Value::Null);
        let prompt = match action {
            "run" => {
                let mut p = payload
                    .get("next_steps")
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(index))
                    .map(|it| strip(&get_str(it, "prompt")).to_string())
                    .unwrap_or_default();
                if p.is_empty() && index == 0 && payload.is_object() {
                    let falsify = payload.get("falsify").filter(|f| f.is_object()).cloned().unwrap_or(json!({}));
                    let a = get_str(&falsify, "next_check");
                    p = strip(&if a.is_empty() { get_str(&payload, "recommended_action") } else { a }).to_string();
                }
                p
            }
            "text" => payload
                .get("prose_nextsteps")
                .and_then(Value::as_array)
                .and_then(|a| a.get(index))
                .map(|v| strip(&super::pyjson::py_str(v)).to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        if prompt.is_empty() {
            return Effect::None;
        }
        self.skip_interpret = true;
        self.input = prompt;
        self.send_current(host, ctx)
    }

    /// `_analysis_findings()`: the findings cached at send time, else the
    /// current context's.
    fn analysis_findings(&self, ctx: &AiContext) -> Vec<Value> {
        if !self.last_analysis_findings.is_empty() {
            return self.last_analysis_findings.iter().filter(|f| f.is_object()).cloned().collect();
        }
        ctx.findings.iter().filter(|f| f.is_object()).cloned().collect()
    }

    fn request_context_extra(&self) -> Option<Value> {
        self.last_request_context.clone()
    }

    /// `clear_conversation` (the caller stops any running worker first).
    pub fn clear(&mut self) {
        let (recent, usage) = (std::mem::take(&mut self.recent_templates), std::mem::take(&mut self.template_usage));
        // `clear_conversation` keeps the Notebook collaboration banner.
        let (collab, digest, pending) = (
            self.nb_collab.take(),
            std::mem::take(&mut self.nb_collab_digest),
            std::mem::take(&mut self.pending_nb_context),
        );
        *self = Session {
            recent_templates: recent,
            template_usage: usage,
            nb_collab: collab,
            nb_collab_digest: digest,
            pending_nb_context: pending,
            ..Default::default()
        };
    }

    /// `set_notebook_collab(header, digest=…)`; `None` hides the banner.
    pub fn set_notebook_collab(&mut self, header: Option<Value>, digest: &str) {
        // An empty dict is falsy in Python: same as no banner.
        self.nb_collab = header.filter(|h| h.as_object().is_some_and(|m| !m.is_empty()));
        self.nb_collab_digest = digest.to_string();
    }

    /// `ask_notebook(prompt, context_text)`: ask *prompt* with the Notebook
    /// digest folded into the sent message only.
    pub fn ask_notebook(&mut self, prompt: &str, context_text: &str, host: &HostState, ctx: &AiContext) -> Effect {
        let p = strip(prompt).to_string();
        if p.is_empty() || self.busy {
            return Effect::None;
        }
        self.pending_nb_context = context_text.to_string();
        self.ask(&p, host, ctx)
    }

    /// `_maybe_emit_notebook_proposal` + `_notify_notebook_reply`.
    fn emit_notebook_outputs(&mut self, text: &str) {
        if self.nb_collab.is_none() {
            return;
        }
        let blocks: Vec<String> = {
            let found: Vec<String> = NB_FENCE_RE.captures_iter(text).map(|c| c[1].to_string()).collect();
            if found.is_empty() { vec![text.to_string()] } else { found }
        };
        for b in blocks {
            let Ok(obj) = serde_json::from_str::<Value>(strip(&b)) else { continue };
            let schema_ok = obj.get("schema").map(|v| match v {
                Value::String(s) => s.starts_with("btf-viewer-nb-proposal/"),
                _ => false,
            }) == Some(true);
            if obj.is_object() && schema_ok && obj.get("operations").is_some_and(Value::is_array) {
                self.nb_proposal_out = Some(obj);
                break;
            }
        }
        self.nb_reply_out = Some(text.to_string());
    }

    /// Template history patch to persist (`_persist_template_history`).
    pub fn template_history_patch(&self) -> Vec<(String, String)> {
        vec![
            ("recent_templates".into(), ui_model::dump_recent(&self.recent_templates)),
            ("template_usage".into(), ui_model::dump_usage(&self.template_usage)),
        ]
    }

    /// `_current_guide_stage`.
    fn guide_stage(&self, host: &HostState) -> String {
        ui_model::guide_stage(
            self.evidence.payload.as_ref(),
            self.investigation_plan.as_ref(),
            prompt::placed_cursor_times(&host.cursors).len() >= 2,
            host.loaded_tabs >= 2,
        )
    }

    /// `_chat_tools`.
    pub fn chat_tools(&self, host: &HostState) -> Vec<Value> {
        let stage = super::elevate_guide_stage_for_template(&self.guide_stage(host), &self.active_template_id);
        prompt::tools_for_mode(host.context_mode(), &stage)
    }

    /// `_chat_max_tokens` (proposal-sized floor while collaborating).
    fn chat_max_tokens(&self, host: &HostState) -> Option<i64> {
        let n = prompt::context_limits(host.context_mode()).max_tokens.map(|n| n as i64).unwrap_or(0);
        if self.nb_collab.is_some() {
            return Some(n.max(NB_PROPOSAL_REPLY_TOKENS));
        }
        (n != 0).then_some(n)
    }

    fn plan_request(&self, host: &HostState, messages: Vec<Value>, tools: Vec<Value>) -> Effect {
        let active = settings::resolve_settings(&host.cfg, None);
        Effect::Request(Box::new(ChatRequestPlan {
            messages,
            tools,
            max_tokens: self.chat_max_tokens(host),
            active,
            response_language: host.language(),
            log_mcp: host.flag("mcp_log"),
        }))
    }

    fn waiting_status(&mut self, host: &HostState) {
        let active = settings::resolve_settings(&host.cfg, None);
        let (_, label, _, _) = settings::preset_info(&active.preset);
        self.set_status(&format!("Waiting for {label} ({})…", active.model), false);
    }

    /// The host starts a request: stamp the cost timer (`_mark_cost_start`).
    pub fn mark_request_started(&mut self) {
        self.busy = true;
        self.cost_started = Some(Instant::now());
    }

    /// `_use_template`: run a template prompt (or a composed prompt when
    /// *template_id* is empty).
    pub fn use_template(&mut self, template_id: &str, prompt: &str, record_usage: bool, host: &HostState, ctx: &AiContext) -> Effect {
        if self.busy {
            return Effect::None;
        }
        if record_usage {
            let (r, u) = ui_model::record_template_use(template_id, &self.recent_templates, &self.template_usage);
            self.recent_templates = r;
            self.template_usage = u;
        }
        self.skip_interpret = true;
        self.active_template_id = template_id.to_string();
        if super::is_agent_template(template_id) {
            let p = template_by_id(template_id).map(|t| t.prompt.chars().take(80).collect::<String>()).unwrap_or_default();
            let goal = if p.is_empty() { "Investigate the main performance problem".to_string() } else { p };
            self.investigation_plan = Some(ui_model::default_plan(&goal));
        } else {
            self.investigation_plan = None;
        }
        if template_id == super::spec_str("compare_template") {
            return Effect::RunCompare { prompt: prompt.to_string() };
        }
        self.input = prompt.to_string();
        self.send_current(host, ctx)
    }

    /// `_run_investigation_template`: a built-in or saved recipe.
    pub fn run_recipe(&mut self, r: &crate::analysis::Recipe, host: &HostState, ctx: &AiContext) -> Effect {
        if self.busy {
            return Effect::None;
        }
        let steps: Vec<Value> = r.steps.iter().map(|s| json!({"id": s, "label": s, "status": "pending"})).collect();
        self.active_template_id = r.id.clone();
        self.investigation_plan = (!steps.is_empty()).then(|| json!({"goal": r.label, "steps": steps}));
        self.skip_interpret = true;
        self.input = crate::analysis::recipe_prompt(r);
        self.send_current(host, ctx)
    }

    /// The tools "Save as template…" keeps: the plan's, else those that ran.
    pub fn recipe_steps(&self) -> Vec<String> {
        let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
        let plan = list(self.investigation_plan.as_ref().and_then(|p| p.get("steps")));
        let ran = || list(self.evidence.payload.as_ref().and_then(|p| p.pointer("/investigation_case/tools_executed")));
        let name = |s: &Value| s.get("id").unwrap_or(s).as_str().unwrap_or_default().to_string();
        let mut steps: Vec<String> = plan.iter().map(name).collect();
        if steps.is_empty() {
            steps = ran().iter().map(name).collect();
        }
        steps.retain(|s| !s.is_empty());
        steps
    }

    /// `_start_investigation`: the `auto_investigate` template (no MRU record).
    pub fn start_investigation(&mut self, host: &HostState, ctx: &AiContext) -> Effect {
        let id = ui_model::ui_str("start_investigation_id");
        match template_by_id(id) {
            Some(t) => self.use_template(t.id, t.prompt, false, host, ctx),
            None => Effect::None,
        }
    }

    /// `query_template`: a built-in template by id (intent chips, Stats /
    /// inspector Ask AI buttons), with optional finding id / extra text.
    pub fn query_template(&mut self, template_id: &str, finding_id: &str, extra: &str, host: &HostState, ctx: &AiContext) -> Effect {
        let Some(t) = template_by_id(template_id) else { return Effect::None };
        let mut prompt = t.prompt.to_string();
        if prompt.is_empty() {
            return Effect::None;
        }
        if !strip(finding_id).is_empty() {
            prompt = format!("{prompt}\n\nfinding_id={}", strip(finding_id));
        }
        if !strip(extra).is_empty() {
            prompt = format!("{prompt}\n\n{}", strip(extra));
        }
        if template_id == "explain_region" {
            prompt = prompt::append_explain_region_bounds(&prompt, &ctx.cursors);
        }
        self.use_template(template_id, &prompt, true, host, ctx)
    }

    /// `_run_compare_template(prompt, idx_a, idx_b, section)`. `n_tabs`:
    /// loaded tabs; `build(a, b)`: `build_compare_context`. With 3+ tabs and no
    /// pair the host shows the pick dialog (`CompareStart::Pick`) and calls
    /// back with the chosen pair.
    pub fn run_compare_template(
        &mut self,
        prompt: &str,
        n_tabs: usize,
        idx: Option<(usize, usize)>,
        build: &mut dyn FnMut(usize, usize) -> Result<AiContext, String>,
        host: &HostState,
    ) -> CompareStart {
        if n_tabs < 2 {
            self.set_status("Open at least two BTF tabs to compare.", false);
            return CompareStart::Effect(Effect::None);
        }
        let (a, b) = match idx {
            Some((a, b)) if a == b => {
                self.set_status("Choose two different traces.", false);
                return CompareStart::Effect(Effect::None);
            }
            Some(ab) => ab,
            None if n_tabs == 2 => (0, 1),
            None => return CompareStart::Pick,
        };
        let ctx = match build(a, b) {
            Ok(c) => c,
            Err(e) => {
                self.set_status(&format!("Compare context error: {e}"), false);
                return CompareStart::Effect(Effect::None);
            }
        };
        if strip(&ctx.findings_text).is_empty() {
            self.set_status("Could not build Trace Compare tables.", false);
            return CompareStart::Effect(Effect::None);
        }
        self.input.clear();
        CompareStart::Effect(self.send_query(prompt, host, &ctx))
    }

    /// `query_trace_compare(idx_a, idx_b, section)`: the Trace Compare
    /// template for two chosen tabs, focused on the dialog's section.
    pub fn query_trace_compare(
        &mut self,
        idx_a: usize,
        idx_b: usize,
        section: &str,
        n_tabs: usize,
        build: &mut dyn FnMut(usize, usize) -> Result<AiContext, String>,
        host: &HostState,
    ) -> Effect {
        let Some(t) = template_by_id(super::spec_str("compare_template")) else { return Effect::None };
        if t.prompt.is_empty() {
            return Effect::None;
        }
        let prompt = prompt::compare_section_prompt(t.prompt, strip(section));
        match self.run_compare_template(&prompt, n_tabs, Some((idx_a, idx_b)), build, host) {
            CompareStart::Effect(e) => e,
            CompareStart::Pick => Effect::None,
        }
    }

    /// `query_validate_experiment(idx_a, idx_b)`.
    pub fn query_validate_experiment(
        &mut self,
        idx_a: usize,
        idx_b: usize,
        n_tabs: usize,
        build: &mut dyn FnMut(usize, usize) -> Result<AiContext, String>,
        host: &HostState,
    ) -> Effect {
        self.skip_interpret = true;
        self.active_template_id.clear();
        match self.run_compare_template(prompt::VALIDATE_EXPERIMENT_PROMPT, n_tabs, Some((idx_a, idx_b)), build, host) {
            CompareStart::Effect(e) => e,
            CompareStart::Pick => Effect::None,
        }
    }

    /// `ask`: a composed prompt with no fixed template.
    pub fn ask(&mut self, prompt: &str, host: &HostState, ctx: &AiContext) -> Effect {
        if strip(prompt).is_empty() {
            return Effect::None;
        }
        self.use_template("", strip(prompt), false, host, ctx)
    }

    /// `send_current`: send the composer text.
    pub fn send_current(&mut self, host: &HostState, ctx: &AiContext) -> Effect {
        if self.busy {
            return Effect::None;
        }
        let query = strip(&self.input).to_string();
        if query.is_empty() {
            return Effect::None;
        }
        if !settings::enabled(&host.cfg) {
            self.set_status("AI is disabled in Settings → AI.", false);
            return Effect::None;
        }
        let skip = self.skip_interpret;
        self.skip_interpret = false;
        let has_conversation = self.entries.iter().any(|e| e.role == "assistant");
        if evidence::should_confirm_interpreted_query(&query, skip, has_conversation) {
            // Free-form Ask: interpret the question and run it as the
            // Investigate template (same as clicking Run investigation).
            self.input.clear();
            self.append(Entry::new("user", &query));
            let (lo, hi) = if ctx.cursors.len() >= 2 {
                (
                    Some(ctx.cursors.iter().cloned().fold(f64::INFINITY, f64::min)),
                    Some(ctx.cursors.iter().cloned().fold(f64::NEG_INFINITY, f64::max)),
                )
            } else {
                (None, None)
            };
            let findings = self.analysis_findings(ctx);
            self.evidence.time_unit = ctx.trace_time_unit.clone();
            let prompt = self.evidence.interpret_and_prompt(&query, &ctx.findings, lo, hi, &findings, &host.knowledge(), host.loaded_tabs, &host.language());
            self.sync_evidence_entry();
            return self.use_template("investigate", &prompt, false, host, ctx);
        }
        self.input.clear();
        self.send_query(&query, host, ctx)
    }

    /// `_send_query`.
    pub fn send_query(&mut self, query: &str, host: &HostState, ctx: &AiContext) -> Effect {
        if !settings::enabled(&host.cfg) {
            self.set_status("AI is disabled in Settings → AI.", false);
            return Effect::None;
        }
        let active = settings::resolve_settings(&host.cfg, None);
        let local = settings::is_local_host(&active.base_url);
        // §9 — fold the Notebook digest in before cloud privacy.
        let nb_context = std::mem::take(&mut self.pending_nb_context);
        let full_query = if nb_context.is_empty() { query.to_string() } else { format!("{query}{NB_CONTEXT_SEP}{nb_context}") };
        let privacy = ui_model::apply_cloud_privacy(&ctx.findings_text, &full_query, local, host.flag("redact_task_names"), host.flag("trace_sensitive"));
        if privacy.blocked {
            self.set_status(&privacy.note, false);
            return Effect::None;
        }
        let mut ctx = ctx.clone();
        if !privacy.findings_text.is_empty() {
            ctx.findings_text = privacy.findings_text.clone();
        }
        let sent_query = if privacy.query.is_empty() { full_query.clone() } else { privacy.query.clone() };
        let shown = if nb_context.is_empty() {
            sent_query.clone()
        } else {
            match sent_query.find(NB_CONTEXT_SEP) {
                Some(cut) => sent_query[..cut].to_string(),
                None => query.to_string(),
            }
        };
        let query = sent_query;
        self.last_failed_query = query.clone();
        self.append(Entry::new("user", &shown));
        self.tool_round = 0;
        self.last_analysis_findings = ctx.findings.iter().filter(|f| f.is_object()).cloned().collect();
        let mode = host.context_mode();
        let inv_summary = self.evidence.context_summary();
        let lang = host.language();
        let auth = ui_model::auth_chip_text(&active);
        let priv_state = ui_model::classify_privacy(local, host.flag("redact_task_names"), host.flag("trace_sensitive"));
        self.last_request_context = Some(json!({
            "mode": prompt::context_mode_label(mode),
            "language": if lang.is_empty() { "English".to_string() } else { lang.clone() },
            "scope": if ctx.scope.is_empty() { "Full Trace".to_string() } else { ctx.scope.clone() },
            "filters": ctx.filters.iter().filter(|f| !f.is_empty()).cloned().collect::<Vec<_>>(),
            "finding_count": ctx.findings.len(),
            "trace_time_unit": ctx.trace_time_unit,
            "privacy": ui_model::privacy_chip(&priv_state),
            "endpoint": auth,
            "template": self.active_template_id,
            "summary": inv_summary,
        }));
        let prior = std::mem::take(&mut self.chat_messages);
        self.chat_messages = prompt::build_chat_messages(&query, &ctx, &lang, &prior, mode, &inv_summary);
        self.waiting_status(host);
        let tools = self.chat_tools(host);
        self.plan_request(host, self.chat_messages.clone(), tools)
    }

    /// `_on_ok`: a chat round finished.
    /// `host` / `ctx`: the current viewer state and `get_context()` (the
    /// evidence layer validates the final reply against them).
    pub fn on_ok(&mut self, turn: &ChatTurn, host: &HostState, ctx: &AiContext) -> Effect {
        self.auth_forced = false;
        let text = strip(&turn.content).to_string();
        let calls = &turn.tool_calls;
        // _record_turn_usage
        let names: Vec<String> = calls.iter().filter(|c| c.is_object()).map(|c| get_str(c, "name")).collect();
        let elapsed = self.cost_started.map_or(0.0, |t| t.elapsed().as_secs_f64());
        self.cost.accumulate(
            turn.usage.0,
            turn.usage.1,
            names.len() as i64,
            names.iter().filter(|n| ui_model::is_trace_query_tool(n)).count() as i64,
            elapsed,
        );
        if !calls.is_empty() {
            self.chat_messages.push(tools::canonical_assistant_tool_message(&json!(text), calls));
        } else if !text.is_empty() {
            self.chat_messages.push(json!({"role": "assistant", "content": text}));
        }
        let mut tools_norm: Vec<ToolCard> = vec![];
        for c in calls.iter().filter(|c| c.is_object()) {
            let raw = get_str(c, "name");
            let name = tools::canonical_tool_name(&raw);
            if !tools::is_viewer_tool(&name) && tools::looks_like_nextstep_pseudo_tool(&raw) {
                continue;
            }
            let args = c.get("arguments").filter(|a| a.is_object()).cloned().unwrap_or(json!({}));
            let (ok_args, err) = match tools::validate_tool_call(&name, &args) {
                Ok(v) => (v, String::new()),
                Err(e) => (Value::Null, e),
            };
            let id = { let i = get_str(c, "id"); if i.is_empty() { format!("call_{}", tools_norm.len()) } else { i } };
            tools_norm.push(ToolCard {
                id,
                name,
                arguments: if super::truthy(&ok_args) { ok_args } else { args },
                error: err,
                status: "pending".into(),
                result: String::new(),
            });
        }
        if !tools_norm.is_empty() {
            if let Some(plan) = self.investigation_plan.as_mut() {
                let names: Vec<String> = tools_norm.iter().map(|t| t.name.clone()).collect();
                ui_model::mark_plan_steps(plan, &names);
            }
            self.batch_seq += 1;
            let batch_id = format!("b{}", self.batch_seq);
            self.pending_batches.insert(batch_id.clone(), Batch { tools: tools_norm.clone() });
            let shown = if text.is_empty() {
                text.clone()
            } else {
                let findings = self.analysis_findings(ctx);
                let t = self.evidence.maybe_linkify(&text, &findings, host.loaded_tabs, &host.language());
                self.sync_evidence_entry();
                t
            };
            let mut e = Entry::new("assistant", &shown);
            e.tools = tools_norm.clone();
            e.batch_id = batch_id.clone();
            e.request_context = self.request_context_extra();
            self.append(e);
            // GUI actions from the model always auto-apply.
            self.busy = false;
            return Effect::ExecuteTools { batch_id, tools: tools_norm };
        }
        self.complete_final_assistant_reply(&text, host, ctx);
        Effect::None
    }

    /// `_apply_tool_batch` after the host ran the tools (one result per tool,
    /// `{"ok", "message", ...}`; a tool card with a validation error should be
    /// answered with `tool_result_payload(false, error)`).
    pub fn apply_tool_results(&mut self, batch_id: &str, results: &[Value], host: &HostState, ctx: &AiContext) -> Effect {
        let Some(batch) = self.pending_batches.get(batch_id).cloned() else { return Effect::None };
        let mut tools = batch.tools.clone();
        // Missing / non-dict results → "missing tool result" (Python parity).
        let results: Vec<Value> = (0..tools.len())
            .map(|i| results.get(i).filter(|r| r.is_object()).cloned().unwrap_or_else(|| tools::tool_result_payload(false, "missing tool result")))
            .collect();
        for (t, res) in tools.iter_mut().zip(&results) {
            let ok = res.get("ok").map_or(true, super::truthy);
            t.status = if ok { "applied" } else { "failed" }.into();
            t.result = match res.get("message") {
                None | Some(Value::Null) => String::new(),
                Some(v) => super::pyjson::py_str(v),
            };
        }
        if let Some(b) = self.pending_batches.get_mut(batch_id) {
            b.tools = tools.clone();
        }
        // The evidence card can have moved it since.
        if let Some(e) = self.entries.iter_mut().rev().find(|e| e.batch_id == batch_id) {
            e.tools = tools.clone();
        }
        let mode = host.context_mode();
        let lang = host.language();
        self.evidence.time_unit = ctx.trace_time_unit.clone();
        for (t, res) in tools.iter().zip(&results) {
            let compact = prompt::compact_tool_result_payload(res, mode, &[]);
            let content = tools::format_tool_result_content(&compact);
            self.chat_messages.push(tools::tool_result_message(&t.id, &t.name, &json!(content)));
            if evidence::is_evidence_panel_tool(&t.name) {
                let findings = self.analysis_findings(ctx);
                self.evidence.update_from_tool_result(&t.name, res, &findings, &host.knowledge(), host.loaded_tabs, &lang);
                self.sync_evidence_entry();
            }
        }
        if self.tool_round >= super::max_tool_rounds(&self.active_template_id) {
            self.complete_final_assistant_reply("", host, ctx);
            self.set_status("Done (tool round limit).", false);
            return Effect::None;
        }
        self.tool_round += 1;
        let final_round = self.tool_round >= super::max_tool_rounds(&self.active_template_id);
        self.continue_with_messages(final_round, host)
    }

    /// `_continue_with_messages`.
    fn continue_with_messages(&mut self, final_round: bool, host: &HostState) -> Effect {
        let lang = host.language();
        let mut messages = self.chat_messages.clone();
        if final_round {
            messages.push(json!({"role": "user", "content": with_language_reminder(prompt_text("tool_round_limit"), &lang)}));
        } else {
            let rem = with_language_reminder("", &lang);
            if !rem.is_empty() {
                messages.push(json!({"role": "user", "content": rem}));
            }
        }
        self.waiting_status(host);
        let tools = if final_round { vec![] } else { self.chat_tools(host) };
        self.plan_request(host, messages, tools)
    }

    /// `_complete_final_assistant_reply`.
    fn complete_final_assistant_reply(&mut self, text: &str, host: &HostState, ctx: &AiContext) {
        let lang = host.language();
        // After tools the model often returns an empty follow-up: synthesize a
        // wrap-up from Evidence so the log is never tools + Evidence only.
        let mut source = strip(text).to_string();
        if source.is_empty() {
            source = self.evidence.sns_fallback_reply(&lang);
        }
        if !source.is_empty() {
            let findings = self.analysis_findings(ctx);
            let body = self.evidence.finalize_assistant_text(&source, &findings, host.loaded_tabs, &lang);
            self.sync_evidence_entry();
            let mut e = Entry::new("assistant", &body);
            e.request_context = self.request_context_extra();
            self.append(e);
        }
        if let Some(plan) = self.investigation_plan.as_mut() {
            ui_model::complete_plan(plan);
        }
        self.evidence.attach_response_validation(&source, &ctx.findings_text, &ctx.cursors, &self.cost.tooltip());
        self.evidence.pin(&lang);
        self.sync_evidence_entry();
        self.done_status_for_text(&source);
        self.busy = false;
        self.emit_notebook_outputs(&source);
        self.stamp_query_complete();
    }

    /// `_done_status_for_text`.
    fn done_status_for_text(&mut self, text: &str) {
        match super::tools_jump_token(text) {
            Some(label) => self.set_status(&format!("Done. Click jump:{label} to annotate the timeline and jump there."), false),
            None => self.set_status("Done.", false),
        }
    }

    /// `_stamp_query_complete`.
    fn stamp_query_complete(&mut self) {
        let elapsed = self.cost.model_time_s;
        if let Some(e) = self.entries.iter_mut().rev().find(|e| e.role == "user") {
            e.turn_complete = true;
            e.analysis_elapsed_s = elapsed;
        }
    }

    /// `_on_err`. Returns the prompt to restore into an empty composer.
    pub fn on_err(&mut self, msg: &str, host: &HostState, ctx: &AiContext) {
        if self.evidence.has_payload() {
            self.complete_final_assistant_reply("", host, ctx);
            if evidence::is_empty_assistant_message_error(msg) {
                return;
            }
        } else {
            self.append(Entry::new("assistant", &format!("(Error) {msg}")));
        }
        let mut tip: String = msg.split('\n').next().unwrap_or("").chars().take(160).collect();
        let last = strip(&self.last_failed_query).to_string();
        if !last.is_empty() && strip(&self.input).is_empty() {
            self.input = last;
        }
        if !tip.is_empty() {
            tip = format!("{tip} — prompt restored; edit and Send to retry.");
        }
        let status = if tip.is_empty() { "Request failed — prompt restored; Send to retry.".to_string() } else { tip };
        self.set_status(&status, true);
        let low = lower(msg);
        if low.contains("http 401") || low.contains("http 403") || low.contains("api key required") {
            self.auth_forced = true;
        }
        self.busy = false;
    }

    /// `_on_cancelled` / `stop_query`.
    pub fn on_cancelled(&mut self) {
        self.set_status("Stopped.", false);
        self.busy = false;
    }

    /// The suggested chip (`_suggested_primary_template_id`). `has_finding`:
    /// a finding is selected, or the analysis has one.
    pub fn suggested_primary_template_id(&self, host: &HostState, has_finding: bool) -> &'static str {
        let named = self.evidence.payload.as_ref().and_then(|p| p.pointer("/finding/id")).is_some_and(|id| !strip(&super::pyjson::py_str(id)).is_empty());
        ui_model::suggest_primary_template(has_finding || named, &self.guide_stage(host))
    }

    /// Bottom quick row (`_rebuild_dynamic_template_chips`).
    pub fn visible_template_ids(&self, host: &HostState, has_finding: bool) -> Vec<String> {
        let compare = super::spec_str("compare_template");
        let smp = super::spec_list("smp_only_templates");
        let applicable = |tid: &str| {
            if tid == compare && host.loaded_tabs < 2 {
                return false;
            }
            !(smp.contains(&tid) && !host.multi_core)
        };
        ui_model::visible_templates(&self.recent_templates, &self.template_usage, &applicable, self.suggested_primary_template_id(host, has_finding))
    }

    /// What stands above the conversation (`_refresh_guide_ui`).
    pub fn guide(&self, host: &HostState) -> Guide {
        let stage = self.guide_stage(host);
        Guide {
            start: stage == "idle" && self.entries.is_empty(),
            issue: if stage == "idle" { String::new() } else { ui_model::issue_card(self.evidence.payload.as_ref()) },
            verify: matches!(stage.as_str(), "investigate" | "verify"),
            estimate: stage == "experiment",
        }
    }

    /// `format_investigation_plan_status` for the plan strip.
    pub fn plan_status(&self, language: &str) -> String {
        let Some(plan) = &self.investigation_plan else { return String::new() };
        let lab = ui_model::evidence_labels(language);
        let steps: Vec<&Value> = plan.get("steps").and_then(Value::as_array).map(|a| a.iter().filter(|s| s.is_object()).collect()).unwrap_or_default();
        let total = steps.len();
        let done = steps.iter().filter(|s| get_str(s, "status") == "done").count();
        let active = steps
            .iter()
            .find(|s| get_str(s, "status") == "active")
            .or_else(|| steps.iter().find(|s| get_str(s, "status") != "done"));
        let step_label = active.map(|s| strip(&super::first_truthy_str(s, &["label", "id"])).to_string()).unwrap_or_default();
        let inv = lab["investigation"].as_str().unwrap_or("Investigation");
        if total == 0 {
            return inv.into();
        }
        if done >= total {
            return format!("{inv}  {done}/{total}  {}", lab["done"].as_str().unwrap_or("done"));
        }
        if !step_label.is_empty() {
            return format!("{inv}  {done}/{total}  {step_label}");
        }
        format!("{inv}  {done}/{total}")
    }

    /// The batches since the last question.
    pub fn answer_batches(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().rev().take_while(|e| e.role != "user").map(|e| e.batch_id.as_str()).filter(|b| !b.is_empty())
    }

    /// Whether one of the batches did something to the window.
    pub fn acted(&self, batches: &[String]) -> bool {
        let mut tools = self.entries.iter().filter(|e| batches.contains(&e.batch_id)).flat_map(|e| &e.tools);
        tools.any(|t| t.status == "applied" && tools::tool_mutates_gui(&t.name))
    }

    /// `_on_tool_action("undo", …)`, after the window was put back.
    pub fn mark_undone(&mut self, batches: &[String]) {
        let kept = self.pending_batches.iter_mut().filter(|(id, _)| batches.contains(id)).flat_map(|(_, b)| &mut b.tools);
        let shown = self.entries.iter_mut().filter(|e| batches.contains(&e.batch_id)).flat_map(|e| &mut e.tools);
        for t in kept.chain(shown).filter(|t| t.status == "applied" && tools::tool_mutates_gui(&t.name)) {
            t.status = "undone".into();
        }
        self.set_status("Reverted last AI GUI actions.", false);
    }

    /// Whether a host-side batch is still waiting for results.
    pub fn has_pending_batch(&self, batch_id: &str) -> bool {
        self.pending_batches.contains_key(batch_id)
    }
}

#[cfg(test)]
mod fold_tests {
    use super::*;

    const MD: &str = "**Verdict:** x\n\n<details class=\"ai-ev-fold ai-ev-fold-l1\">\n<summary>Graph</summary>\n\nA\n\n</details>\n\n<details class=\"ai-ev-fold ai-ev-fold-l1\" open>\n<summary>Details</summary>\n\nB\n<details class=\"ai-ev-fold ai-ev-fold-l2\">\n<summary>Inner</summary>\n- c\n</details>\n\n</details>";

    #[test]
    fn evidence_fold_state() {
        let mut s = Session::new(&AiSettingsMap::new());
        s.evidence.evidence_md = Some(MD.to_string());
        s.evidence.sync_seq += 1;
        s.sync_evidence_entry();
        let ids = evidence::evidence_panel_inner_fold_ids(MD);
        assert_eq!(ids.len(), 3);
        // `open` attr → not in the closed set; others closed by default.
        assert!(s.closed_ev_folds.contains(&ids[0]));
        assert!(!s.closed_ev_folds.contains(&ids[1]));
        assert!(s.closed_ev_folds.contains(&ids[2]));
        assert_eq!(s.entries.iter().filter(|e| e.role == "evidence").count(), 1);
        // Open one fold.
        s.toggle_ev_fold(true, &ids[0]);
        assert!(s.open_ev_folds.contains(&ids[0]) && !s.closed_ev_folds.contains(&ids[0]));
        // Expand all / collapse all.
        s.toggle_ev_fold(true, evidence::EVIDENCE_SUBFOLDS_ALL);
        assert!(s.ev_subfolds_expanded() && s.closed_ev_folds.is_empty());
        s.toggle_ev_fold(false, evidence::EVIDENCE_SUBFOLDS_ALL);
        assert!(!s.ev_subfolds_expanded());
        assert!(ids.iter().all(|f| s.closed_ev_folds.contains(f)));
        // A single toggle clears the expand-all marker.
        s.toggle_ev_fold(true, evidence::EVIDENCE_SUBFOLDS_ALL);
        s.toggle_ev_fold(false, &ids[1]);
        assert!(!s.ev_subfolds_expanded() && s.closed_ev_folds.contains(&ids[1]));
        // A re-sync replaces the entry (still one) and drops the marker.
        s.toggle_ev_fold(true, evidence::EVIDENCE_SUBFOLDS_ALL);
        s.evidence.sync_seq += 1;
        s.sync_evidence_entry();
        assert!(!s.ev_subfolds_expanded());
        assert_eq!(s.entries.iter().filter(|e| e.role == "evidence").count(), 1);
    }

    #[test]
    fn what_stands_above_the_conversation() {
        let host = HostState::default();
        let mut s = Session::default();
        assert_eq!(s.guide(&host), Guide { start: true, ..Default::default() });
        s.evidence.payload = Some(json!({"finding": {"id": "F1", "title": "Late", "task": "CS[22]"}}));
        let g = s.guide(&host);
        assert!(!g.start && g.issue == "CURRENT ISSUE\nLate · CS[22]", "{g:?}");
        // A finding that is known counts, whether it is selected or not.
        for (id, want) in [("F1", "explain_finding"), ("", "investigate")] {
            s.evidence.payload = Some(json!({"finding": {"id": id, "title": "Late"}, "evidence": [{"text": "x"}]}));
            assert_eq!(s.suggested_primary_template_id(&host, false), want);
        }
    }

    #[test]
    fn next_step_without_payload_is_noop() {
        let mut s = Session::new(&AiSettingsMap::new());
        let eff = s.run_next_step("run", 0, &HostState::default(), &AiContext::default());
        assert!(matches!(eff, Effect::None));
        assert!(s.input.is_empty());
    }

    /// The evidence card comes above the answer whose tools ran.
    #[test]
    fn results_go_to_the_answer_that_asked() {
        let mut s = Session::default();
        let tool = ToolCard { name: "highlight_task".into(), status: "pending".into(), ..Default::default() };
        s.pending_batches.insert("b1".into(), Batch { tools: vec![tool.clone()] });
        s.append(Entry::new("evidence", "card"));
        let mut answer = Entry::new("assistant", "Look here.");
        (answer.tools, answer.batch_id) = (vec![tool], "b1".into());
        s.append(answer);
        s.apply_tool_results("b1", &[json!({"ok": true, "message": "done"})], &HostState::default(), &AiContext::default());
        let status = |i: usize| s.entries[i].tools.iter().map(|t| t.status.as_str()).collect::<Vec<_>>();
        assert_eq!((status(0), status(1)), (vec![], vec!["applied"]));
    }

    #[test]
    fn a_recipe_runs_as_a_plan() {
        let r = crate::analysis::builtin_recipes().remove(2);
        let mut host = HostState::default();
        for (k, v) in [("enabled", "true"), ("preset", "custom"), ("custom_base_url", "http://127.0.0.1:9/v1"), ("custom_model", "m")] {
            host.cfg.insert(k.into(), v.into());
        }
        let mut s = Session::default();
        s.run_recipe(&r, &host, &AiContext::default());
        assert_eq!(s.active_template_id, "regression");
        assert_eq!(s.recipe_steps(), ["compare_performance", "regression_explain", "validate_experiment", "generate_report"]);
        assert!(s.entries.iter().any(|e| e.role == "user" && e.text.starts_with("Run the A/B Regression Investigation. Preferred tools: compare_performance; ")));
        assert!(Session::default().recipe_steps().is_empty());
    }

    #[test]
    fn saved_knowledge_is_matched_with_the_investigated_finding() {
        let mut s = Session::default();
        let seen = |s: &mut Session, saved: &str, data: Value| {
            let mut host = HostState::default();
            host.cfg.insert("user_historical_knowledge".into(), saved.into());
            let tool = ToolCard { name: "investigate".into(), ..Default::default() };
            s.pending_batches.insert("b".into(), Batch { tools: vec![tool] });
            s.apply_tool_results("b", &[json!({"ok": true, "data": data})], &host, &AiContext::default());
            s.evidence.payload.as_ref().unwrap()["historical_knowledge"]["message"].as_str().unwrap().to_string()
        };
        let late = || json!({"finding": {"title": "Late", "task": "CS[22]"}, "historical_knowledge": {"message": "No historical match"}});
        let saved = r#"[{"task": "cs[22]", "issue": "Bus lock", "fix": "Pin it"}]"#;
        let known = "This resembles the Bus lock issue — known fix: Pin it";
        assert_eq!(seen(&mut s, "", late()), "No historical match");
        assert_eq!(seen(&mut s, saved, late()), known);
        assert_eq!(seen(&mut s, saved, json!({"conclusion": "Checked"})), known, "a step without a finding keeps it");
    }
}
