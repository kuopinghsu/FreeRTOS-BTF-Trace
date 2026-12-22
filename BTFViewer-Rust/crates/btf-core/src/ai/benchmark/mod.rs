//! The `ai-test` command: score AI replies against a dataset of expected
//! facts, either the replies stored in the dataset or those of live models.
//! Port of `_cli_ai_test_run` (`cli.py`) and the benchmark part of
//! `ai_case.py`; `tools/ai_test_parity.sh` compares both.
mod markdown;
pub(crate) mod pyerr;
mod run;
mod score;
mod suite;
#[cfg(test)]
mod tests;
mod xml;

pub use markdown::{format_markdown, merge_report, parse_markdown};
pub use run::{parse_context_modes, prompt_context, run_live, run_offline, Block, Live, Offline};
pub use score::{score_adversarial, score_case, score_response, Rates, Reply, Row};
pub use suite::{load_dataset, load_suite, select_cases, select_models, ModelSpec, Suite};

use super::prompt::context_mode_label;
use crate::compare::pyfmt::lower;
use crate::stats::common::py_round;
use std::io::Write;

/// `AI_LIVE_RETRY_DELAY_S`
const RETRY_DELAY_S: f64 = 10.0;

/// The options of `ai-test`. A text left empty was not given.
#[derive(Clone, Debug, Default)]
pub struct AiTestArgs {
    pub dataset: Option<String>,
    pub fail_under: Option<i64>,
    pub config: String,
    pub models: String,
    pub only_cases: String,
    pub base_url: String,
    pub insecure: bool,
    pub output: String,
    pub replace_report: bool,
    pub context_mode: String,
    pub compare_context: bool,
}

/// The exit code; what Python prints goes to `out` and `err`.
/// `default_dataset`: the dataset when neither `args` nor the suite names one.
pub fn run_ai_test(args: &AiTestArgs, default_dataset: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_ai_test_with_delay(args, default_dataset, RETRY_DELAY_S, out, err)
}

/// [`run_ai_test`] with another wait between two tries of a request, for the parity check.
#[doc(hidden)]
pub fn run_ai_test_with_delay(args: &AiTestArgs, default_dataset: &str, delay_s: f64, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run::run_command(args, default_dataset, delay_s, out, err).unwrap_or_else(|e| {
        let _ = writeln!(err, "error: {e}");
        1
    })
}

/// `int(round(sum(row.overall) / len(rows)))`, 0 without rows.
fn mean(values: impl ExactSizeIterator<Item = i64>) -> i64 {
    let n = values.len();
    if n == 0 { 0 } else { py_round(values.sum::<i64>() as f64 / n as f64) }
}

/// `format_benchmark_report`: the plain table for the terminal.
fn report(run_id: &str, rows: &[Row]) -> String {
    let mut out = format!("AI Benchmark #{run_id}\n\nCases: {}\n\n", rows.len());
    for r in rows {
        out.push_str(&format!("  {:24} {:>3}  {}\n", r.name(), r.overall, r.flag()));
    }
    if !rows.is_empty() {
        out.push_str(&format!("\nOverall {}\n", mean(rows.iter().map(|r| r.overall))));
    }
    out
}

/// A model's name in a report; with more than one context mode, that too.
fn block_id(model: &str, mode: &str, multi: bool) -> String {
    if multi { format!("{model} ({})", context_mode_label(mode)) } else { model.into() }
}

/// `benchmark_model_category`
fn model_category(model: &str) -> &'static str {
    let low = lower(model);
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if has(&["gemini"]) {
        if has(&["flash-lite", "flash_lite"]) {
            "Cloud / fast"
        } else if has(&["pro"]) {
            "Cloud / frontier"
        } else {
            "Cloud"
        }
    } else if has(&["gpt-", "gpt4", "claude", "kimi", "moonshot"]) {
        "Cloud"
    } else if has(&["phi4", "phi-4"]) {
        "Local / historical baseline"
    } else if has(&["35b", "a3b"]) {
        "Local / experimental"
    } else if has(&["27b", "26b", "14b", "32b"]) {
        "Local / high-quality"
    } else {
        "Local / practical"
    }
}
