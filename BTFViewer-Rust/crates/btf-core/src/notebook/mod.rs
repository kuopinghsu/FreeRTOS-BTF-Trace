//! Investigation Notebook — the pure (UI-free) model of
//! `investigation_notebook.py`, with the AI proposal layer of
//! `investigation_ai.py` in [`ai`]. Byte-for-byte parity with Python is
//! checked by `tools/notebook_parity.sh`.
//!
//! # API summary
//!
//! Investigations, bookmarks, links, evidence cards, history stacks,
//! sections, headers and proposals are `serde_json::Value` dicts with the
//! Python key order (`preserve_order`). Every function takes `&Value` and
//! returns a **new** value; nothing is mutated and no clock is read
//! (timestamps such as `updated_at` / `now` are caller-supplied strings).
//!
//! Each fallible Python function has two Rust forms:
//! * `try_foo(...) -> PyResult<T>` raises a [`PyErr`] exactly where Python
//!   would raise on a malformed input (the parity harness uses these);
//! * `foo(...) -> T` never fails: when Python would raise it returns the
//!   fallback named in its doc comment (edits: the input unchanged).
//!
//! Python `None` for an optional dict / list argument is `None` (or
//! `Some(&Value::Null)`); `str` keyword defaults `""` are `""`.
//!
//! * **Construction / editing** — [`new_investigation`], [`add_bookmark`],
//!   [`add_evidence`] (+ [`AddEvidenceArgs`]), [`update_evidence_explanation`],
//!   [`apply_evidence_edit`], [`update_bookmark`], [`remove_bookmark`],
//!   [`move_bookmark`], [`link_bookmarks`], [`unlink_bookmarks`],
//!   [`set_conclusion`], [`add_unresolved_question`],
//!   [`remove_unresolved_question`], [`normalize_ref`].
//! * **Evidence cards** — [`normalize_evidence_card`],
//!   [`evidence_card_is_measured`], [`guard_evidence_changes`].
//! * **Status** — [`derive_status`], [`set_status`], [`touch_investigation`],
//!   [`migrate_investigation`].
//! * **Presentation** — [`investigation_sections`], [`investigation_header`],
//!   [`evidence_nav_targets`], [`evidence_scope_restore_plan`],
//!   [`conclusion_evidence_chains`].
//! * **History** — [`empty_notebook_history`], [`push_notebook_state`],
//!   [`notebook_undo`], [`notebook_redo`], [`notebook_goto`],
//!   [`notebook_history_state`].
//! * **Trace binding** — [`trace_identity`], [`detect_broken_references`].
//! * **Serialisation** — [`dump_investigation`], [`load_investigation`]
//!   (dict or JSON text in a `Value::String`), [`load_investigation_str`].
//! * **Findings** — [`investigation_from_case`], [`top_findings_for_start`],
//!   [`scaffold_investigation_from_findings`]. Findings are the dicts of
//!   `panel.build_analysis_findings()`, i.e.
//!   `crate::ai::context::build_context(Some(&trace), &vs).findings`.
//! * **AI layer** ([`ai`]) — `NB_AI_ACTIONS`, `nb_ai_action_reason`,
//!   `parse_question_suggestion`, `parse_reply_blocks`,
//!   `extract_notebook_proposal`, `looks_like_truncated_proposal`,
//!   `summarize_notebook_proposal_for_chat`, `collaborate_header` /
//!   `_context` / `_digest`, `strip_model_secrets`, `validate_proposal`,
//!   `proposal_diff`, `apply_proposal`.
//!
//! Dict-valued Python constants (`*_LABELS`) are `&[(key, label)]` tables;
//! look one up with [`label`].
pub mod ai;
mod history;
mod model;
mod present;
pub(crate) mod py;
mod refs;
mod seed;
pub(crate) mod sha256;
#[cfg(test)]
mod tests;

pub use history::*;
pub use model::*;
pub use present::*;
pub use py::{PyErr, PyResult};
pub use refs::*;
pub use seed::*;

pub const INVESTIGATION_SCHEMA: &str = "btf-viewer-investigation/2";

// --- Durable investigation status (schema/2) -------------------------------
pub const NB_STATUS_OPEN: &str = "open";
pub const NB_STATUS_NEEDS_EVIDENCE: &str = "needs_evidence";
pub const NB_STATUS_READY: &str = "ready_to_conclude";
pub const NB_STATUS_CLOSED: &str = "closed";
pub const NOTEBOOK_STATUSES: &[&str] = &[NB_STATUS_OPEN, NB_STATUS_NEEDS_EVIDENCE, NB_STATUS_READY, NB_STATUS_CLOSED];
pub const NOTEBOOK_STATUS_LABELS: &[(&str, &str)] = &[
    (NB_STATUS_OPEN, "Open"),
    (NB_STATUS_NEEDS_EVIDENCE, "Needs evidence"),
    (NB_STATUS_READY, "Ready to conclude"),
    (NB_STATUS_CLOSED, "Closed"),
];

// --- Six-section presentation ----------------------------------------------
pub const NB_SECTION_ORDER: &[&str] = &["question", "scope", "hypotheses", "evidence", "open_checks", "conclusion"];
pub const NB_SECTION_LABELS: &[(&str, &str)] = &[
    ("question", "Question"),
    ("scope", "Scope"),
    ("hypotheses", "Hypotheses"),
    ("evidence", "Evidence"),
    ("open_checks", "Open checks"),
    ("conclusion", "Conclusion"),
];
pub const NB_EMPTY_FROM_FINDINGS: &str = "Start from current Findings";
pub const NB_EMPTY_BLANK: &str = "Start a blank investigation";

// --- Bookmark types ----------------------------------------------------------
pub const BM_OBSERVATION: &str = "observation";
pub const BM_HYPOTHESIS: &str = "hypothesis";
pub const BM_SUPPORTING: &str = "supporting";
pub const BM_CONTRADICTING: &str = "contradicting";
pub const BM_VERIFICATION: &str = "verification";
pub const BM_CONCLUSION: &str = "conclusion";
pub const BOOKMARK_TYPES: &[&str] =
    &[BM_OBSERVATION, BM_HYPOTHESIS, BM_SUPPORTING, BM_CONTRADICTING, BM_VERIFICATION, BM_CONCLUSION];
pub const BOOKMARK_TYPE_LABELS: &[(&str, &str)] = &[
    (BM_OBSERVATION, "Observation"),
    (BM_HYPOTHESIS, "Hypothesis"),
    (BM_SUPPORTING, "Supporting evidence"),
    (BM_CONTRADICTING, "Contradicting evidence"),
    (BM_VERIFICATION, "Verification step"),
    (BM_CONCLUSION, "Conclusion"),
];
pub const FACT_TYPES: &[&str] = &[BM_OBSERVATION, BM_SUPPORTING, BM_VERIFICATION];
pub const INTERPRETATION_TYPES: &[&str] = &[BM_HYPOTHESIS, BM_CONCLUSION];

// --- Reference kinds ---------------------------------------------------------
pub const REF_FINDING: &str = "finding";
pub const REF_METRIC: &str = "metric";
pub const REF_ENTITY: &str = "entity";
pub const REF_RANGE: &str = "range";
pub const REF_EVIDENCE: &str = "evidence";
pub const REF_KINDS: &[&str] = &[REF_FINDING, REF_METRIC, REF_ENTITY, REF_RANGE, REF_EVIDENCE];

// --- Link relations ----------------------------------------------------------
pub const LINK_RELATIONS: &[&str] = &["supports", "contradicts", "verifies", "concludes", "relates"];

// --- Structured evidence cards (schema/2) ------------------------------------
pub const EV_SOURCE_TIMELINE: &str = "Timeline";
pub const EV_SOURCE_STATISTICS: &str = "Statistics";
pub const EV_SOURCE_FINDINGS: &str = "Analysis Findings";
pub const EV_SOURCE_COMPARE: &str = "Trace Compare";
pub const EV_SOURCE_USER: &str = "User note";
pub const EV_SOURCE_AI: &str = "AI suggestion";
pub const EVIDENCE_SOURCES: &[&str] = &[
    EV_SOURCE_TIMELINE,
    EV_SOURCE_STATISTICS,
    EV_SOURCE_FINDINGS,
    EV_SOURCE_COMPARE,
    EV_SOURCE_USER,
    EV_SOURCE_AI,
];
pub const EV_KIND_MEASURED: &str = "measured";
pub const EV_KIND_DERIVED: &str = "derived";
pub const EV_KIND_HEURISTIC: &str = "heuristic";
pub const EV_KIND_ESTIMATE: &str = "estimate";
pub const EVIDENCE_KINDS: &[&str] = &[EV_KIND_MEASURED, EV_KIND_DERIVED, EV_KIND_HEURISTIC, EV_KIND_ESTIMATE];
pub const EVIDENCE_KIND_LABELS: &[(&str, &str)] = &[
    (EV_KIND_MEASURED, "Measured"),
    (EV_KIND_DERIVED, "Derived"),
    (EV_KIND_HEURISTIC, "Heuristic"),
    (EV_KIND_ESTIMATE, "Simulation / estimate"),
    ("", "User note"),
];
pub const EV_AUTHOR_USER: &str = "user";
pub const EV_AUTHOR_BTFVIEWER: &str = "btfviewer";
pub const EV_AUTHOR_AI: &str = "ai";
pub const EVIDENCE_AUTHORS: &[&str] = &[EV_AUTHOR_USER, EV_AUTHOR_BTFVIEWER, EV_AUTHOR_AI];
/// Fields of a measured card no user edit / AI proposal may change.
pub const EVIDENCE_PROTECTED_FIELDS: &[&str] =
    &["source", "kind", "author", "trace_id", "scope", "task", "core", "value", "unit"];
/// Evidence-bearing bookmark types (the ones the Evidence section renders).
pub const EVIDENCE_BOOKMARK_TYPES: &[&str] = &[BM_OBSERVATION, BM_SUPPORTING, BM_CONTRADICTING];

/// Look `key` up in one of the `*_LABELS` tables (`TABLE.get(key)`).
pub fn label(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}
