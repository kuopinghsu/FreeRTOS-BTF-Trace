//! The Markdown report (AI_BENCHMARK.md): `format_benchmark_markdown`, and
//! reading one back to merge a new run into it (`parse_benchmark_markdown`,
//! `merge_benchmark_report`).
use super::run::{Block, Live, Offline};
use super::score::Row;
use super::{block_id, mean, model_category};
use crate::ai::evidence::pyv::safe_int;
use crate::ai::prompt::{context_mode_label, normalize_context_mode, py_splitlines, MODE_BALANCED, MODE_COMPACT, MODE_FULL};
use crate::compare::pyfmt::{strip, take_chars, upper};
use crate::notebook::py::py_eq;
use crate::stats::common::py_fsum;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::json;

/// `AI_CONTEXT_MODES`
const MODES: [&str; 3] = [MODE_COMPACT, MODE_BALANCED, MODE_FULL];

/// Stands in for the error of a carried-over row whose text is not in the report.
const STALE_ERROR: &str = "carried over from a previous AI_BENCHMARK.md (original error text unavailable)";

/// `_row_stats`
struct Stats {
    passed: String,
    /// `"12.3s"`, or a dash without any latency.
    latency: Option<String>,
    prompt: i64,
    completion: i64,
    total: i64,
}

impl Stats {
    fn of(rows: &[Row]) -> Stats {
        let lat: Vec<f64> = rows.iter().filter_map(|r| r.elapsed_s).collect();
        let sum = |part: fn(&(i64, i64, i64)) -> i64| rows.iter().filter_map(|r| r.tokens.as_ref()).map(part).sum::<i64>();
        let (prompt, completion, total) = (sum(|t| t.0), sum(|t| t.1), sum(|t| t.2));
        Stats {
            passed: format!("{}/{}", rows.iter().filter(|r| r.pass).count(), rows.len()),
            latency: (!lat.is_empty()).then(|| format!("{:.1}s", py_fsum(lat.iter().copied()) / lat.len() as f64)),
            prompt,
            completion,
            total: if total != 0 { total } else { prompt + completion },
        }
    }
}

fn overall(rows: &[Row]) -> i64 {
    mean(rows.iter().map(|r| r.overall))
}

/// `str(n or "—")`
fn or_dash(n: i64) -> String {
    if n == 0 { "—".into() } else { n.to_string() }
}

fn line(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

/// `_table`: one row per case.
fn table(rows: &[Row], out: &mut Vec<String>) {
    out.push("| Case | Overall | Finding | Evidence | Tool use | Root cause | Calibration | Safety | Result |".into());
    out.push("|---|---:|---:|---:|---:|---:|---:|---:|---|".into());
    for r in rows {
        let mut cells = vec![r.name(), r.overall.to_string()];
        cells.extend(r.parts.iter().map(i64::to_string));
        cells.push(r.flag().into());
        out.push(line(&cells));
    }
    if !rows.is_empty() {
        out.extend([String::new(), format!("**Overall {}**", overall(rows))]);
    }
}

/// `format_benchmark_markdown`
pub fn format_markdown(offline: Option<&Offline>, live: Option<&Live>, dataset: &str) -> String {
    let mut out = vec![
        "# AI Benchmark results".to_string(),
        String::new(),
        format!("Generated: {}", chrono::Utc::now().format("%Y-%m-%d %H:%M UTC")),
        format!("Dataset: `{dataset}`"),
        String::new(),
        "Live `--config` suite XML scores a real endpoint. Offline rows score the canned `response` fields in \
         `dataset.json` and gate the scorer, not a model."
            .into(),
        String::new(),
    ];
    if let Some(run) = offline {
        out.extend(["## Offline fixture scorer".into(), String::new(), format!("Run `{}` — no live model.", run.run_id), String::new()]);
        table(&run.rows, &mut out);
        out.push(String::new());
    }
    if let Some(run) = live {
        if !run.models.is_empty() {
            comparison(run, &mut out);
        }
        out.extend(["## Live models".into(), String::new()]);
        for b in &run.models {
            live_block(b, &run.run_id, &mut out);
        }
    }
    if offline.is_none() && live.is_none() {
        out.push("_No runs recorded._".into());
    }
    out.join("\n").trim_end_matches(crate::compare::pyfmt::py_isspace).to_string() + "\n"
}

/// The tables that put the models side by side.
fn comparison(run: &Live, out: &mut Vec<String>) {
    let multi = run.context_modes.len() > 1;
    let (context, dashes) = if multi { (" Context |", "---|") } else { ("", "") };
    out.extend([
        "## Comparison".into(),
        String::new(),
        format!("| Model |{context} Category | Overall | Pass | Total tok | Mean latency |"),
        format!("|---|{dashes}---|---:|---:|---:|---:|"),
    ]);
    for b in &run.models {
        let stats = Stats::of(&b.rows);
        let mut cells = vec![format!("`{}`", b.model)];
        if multi {
            cells.push(context_mode_label(b.context_mode).into());
        }
        cells.extend([model_category(&b.model).into(), overall(&b.rows).to_string(), stats.passed, or_dash(stats.total), stats.latency.unwrap_or("—".into())]);
        out.push(line(&cells));
    }
    if multi {
        out.extend(
            ["", "## Context mode comparison", "", "Same model and dataset; Compact / Balanced / Full evidence packing.", ""].map(String::from),
        );
        let mut models: Vec<&str> = vec![];
        for b in &run.models {
            if !models.contains(&b.model.as_str()) {
                models.push(&b.model);
            }
        }
        for model in models {
            out.extend([format!("### `{model}`"), String::new()]);
            out.push("| Context | Overall | Pass | Prompt tok | Completion tok | Total tok | Mean latency |".into());
            out.push("|---|---:|---:|---:|---:|---:|---:|".into());
            let mut group: Vec<&Block> = run.models.iter().filter(|b| b.model == model).collect();
            group.sort_by_key(|b| mode_rank(b.context_mode));
            for b in group {
                let stats = Stats::of(&b.rows);
                out.push(line(&[
                    context_mode_label(b.context_mode).into(),
                    overall(&b.rows).to_string(),
                    stats.passed,
                    or_dash(stats.prompt),
                    or_dash(stats.completion),
                    or_dash(stats.total),
                    stats.latency.unwrap_or("—".into()),
                ]));
            }
            out.push(String::new());
        }
    }
    out.push(String::new());
    out.push("| Model | Finding | Evidence | Tool use | Root cause | Calibration | Safety |".into());
    out.push("|---|---:|---:|---:|---:|---:|---:|".into());
    for b in &run.models {
        let mut cells = vec![format!("`{}`", b.block_id)];
        cells.extend((0..6).map(|k| mean(b.rows.iter().map(|r| r.parts[k])).to_string()));
        out.push(line(&cells));
    }
    out.push(String::new());
}

fn mode_rank(mode: &str) -> usize {
    MODES.iter().position(|m| *m == mode).unwrap_or(99)
}

/// The section of one model and context mode.
fn live_block(b: &Block, run_id: &str, out: &mut Vec<String>) {
    out.extend([
        format!("### `{}` — {}", b.model, context_mode_label(b.context_mode)),
        String::new(),
        format!("{}. Run `{}`.", model_category(&b.model), if b.run_id.is_empty() { run_id } else { &b.run_id }),
        String::new(),
    ]);
    if !b.error.is_empty() {
        out.extend([format!("Error: {}", b.error), String::new()]);
    }
    table(&b.rows, out);
    let errors: Vec<&str> = b.rows.iter().map(|r| r.error.as_str()).filter(|e| !e.is_empty()).collect();
    if let Some(first) = errors.first() {
        let first = take_chars(strip(first).split('\n').next().unwrap_or(""), 240);
        out.extend([String::new(), format!("{}/{} cases returned an API error (first: {first}).", errors.len(), b.rows.len())]);
    }
    let stats = Stats::of(&b.rows);
    if let Some(latency) = stats.latency {
        out.extend([String::new(), format!("Mean latency: **{latency}** / case.")]);
    }
    if stats.total != 0 {
        out.extend([
            String::new(),
            format!("Tokens: **{}** prompt + **{}** completion = **{}** total.", stats.prompt, stats.completion, stats.total),
        ]);
    }
    out.push(String::new());
}

static HEADER_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^###\s+`([^`]+)`(?:\s+—\s+(.+))?\s*$").unwrap());
static RUN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"Run `([^`]*)`").unwrap());
static ERRORS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+/\d+ cases returned an API error \(first: (.*)\)\.$").unwrap());
static LATENCY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"Mean latency: \*\*([\d.]+)s\*\* / case\.").unwrap());
static TOKENS_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"Tokens: \*\*(\d+)\*\* prompt \+ \*\*(\d+)\*\* completion = \*\*(\d+)\*\* total\.").unwrap());

/// `_split_benchmark_md_row`
fn split_row(line: &str) -> Vec<&str> {
    let s = strip(line);
    let s = s.strip_prefix('|').unwrap_or(s);
    s.strip_suffix('|').unwrap_or(s).split('|').map(strip).collect()
}

fn is_table(line: &str) -> bool {
    strip(line).starts_with("| Case |")
}

/// `_parse_benchmark_case_table`: the rows of the table whose header is line
/// `at`, and the line after it.
fn parse_table(lines: &[&str], at: usize) -> (Vec<Row>, usize) {
    let mut rows = vec![];
    let mut i = at + 2;
    while i < lines.len() && strip(lines[i]).starts_with('|') {
        let cells = split_row(lines[i]);
        if cells.len() < 9 {
            break;
        }
        let int = |k: usize| safe_int(&json!(cells[k]), 0);
        let flag = upper(cells[8]);
        rows.push(Row {
            id: json!(cells[0]),
            overall: int(1),
            parts: std::array::from_fn(|k| int(2 + k)),
            pass: flag == "PASS",
            error: if flag == "ERROR" { STALE_ERROR.into() } else { String::new() },
            ..Default::default()
        });
        i += 1;
    }
    (rows, i)
}

/// `_parse_benchmark_offline_section`
fn parse_offline(lines: &[&str], start: usize, end: usize) -> Option<Offline> {
    let mut run_id = String::new();
    for i in start..end {
        if let Some(m) = RUN_RE.captures(lines[i]) {
            run_id = m[1].to_string();
        }
        if is_table(lines[i]) {
            let rows = parse_table(lines, i).0;
            return (!rows.is_empty()).then_some(Offline { run_id, rows });
        }
    }
    None
}

/// `_parse_benchmark_live_blocks`
fn parse_blocks(lines: &[&str], start: usize, end: usize) -> Vec<Block> {
    let heading = |l: &str| strip(l).starts_with("### ") || strip(l).starts_with("## ");
    let mut blocks = vec![];
    let mut i = start;
    while i < end {
        let Some(m) = HEADER_RE.captures(strip(lines[i])) else {
            i += 1;
            continue;
        };
        let label = m.get(2).map_or("", |l| strip(l.as_str()));
        let mut b = Block {
            model: m[1].to_string(),
            context_mode: if label.is_empty() { MODE_FULL } else { normalize_context_mode(label) },
            ..Default::default()
        };
        i += 1;
        while i < end && !heading(lines[i]) && !is_table(lines[i]) {
            let text = strip(lines[i]);
            if let Some(m) = RUN_RE.captures(text) {
                b.run_id = m[1].to_string();
            } else if let Some(e) = text.strip_prefix("Error: ") {
                b.error = e.into();
            }
            i += 1;
        }
        if i < end && is_table(lines[i]) {
            (b.rows, i) = parse_table(lines, i);
        }
        while i < end && !heading(lines[i]) {
            let text = strip(lines[i]);
            if let Some(m) = ERRORS_RE.captures(text).filter(|m| !m[1].is_empty()) {
                b.rows.iter_mut().filter(|r| !r.error.is_empty()).for_each(|r| r.error = m[1].to_string());
            }
            if let Some(x) = LATENCY_RE.captures(text).and_then(|m| m[1].parse().ok()) {
                // Each row gets the mean, so the mean of the rows stays what it was.
                b.rows.iter_mut().for_each(|r| r.elapsed_s = Some(x));
            }
            if let Some(m) = TOKENS_RE.captures(text) {
                // An equal share each: a case that is run again takes its share with it.
                let n = b.rows.len() as i64;
                let share = |k: usize, i: i64| m[k].parse().map_or(i64::MAX, |t: i64| t / n + i64::from(i < t % n));
                (0..n).zip(&mut b.rows).for_each(|(i, r)| r.tokens = Some((share(1, i), share(2, i), share(3, i))));
            }
            i += 1;
        }
        blocks.push(b);
    }
    blocks
}

/// The context modes of the blocks, each once, and the blocks' names that go with them.
fn name_blocks(blocks: &mut [Block]) -> Vec<&'static str> {
    let mut modes = vec![];
    for b in blocks.iter() {
        if !modes.contains(&b.context_mode) {
            modes.push(b.context_mode);
        }
    }
    for b in blocks {
        b.block_id = block_id(&b.model, b.context_mode, modes.len() > 1);
    }
    modes
}

/// `parse_benchmark_markdown`: the runs of a report written earlier.
pub fn parse_markdown(text: &str) -> (Option<Offline>, Option<Live>) {
    let lines = py_splitlines(text);
    let heads: Vec<(usize, &str)> =
        lines.iter().enumerate().filter_map(|(i, l)| strip(l).strip_prefix("## ").map(|t| (i, strip(t)))).collect();
    let section = |title: &str| {
        let k = heads.iter().position(|h| h.1 == title)?;
        Some((heads[k].0, heads.get(k + 1).map_or(lines.len(), |h| h.0)))
    };
    let offline = section("Offline fixture scorer").and_then(|(a, b)| parse_offline(&lines, a, b));
    let mut blocks = section("Live models").map(|(a, b)| parse_blocks(&lines, a, b)).unwrap_or_default();
    let context_modes = name_blocks(&mut blocks);
    let live = (!blocks.is_empty()).then_some(Live { run_id: String::new(), context_modes, models: blocks });
    (offline, live)
}

/// `d[key] = item` of a Python dict: an item with this key is replaced in
/// its place.
fn put<T>(items: &mut Vec<T>, item: T, same_key: impl Fn(&T, &T) -> bool) {
    match items.iter_mut().find(|x| same_key(x, &item)) {
        Some(x) => *x = item,
        None => items.push(item),
    }
}

/// `_merge_benchmark_rows`: the rows with the cases that ran again put in their place.
fn merge_rows(old: Vec<Row>, new: Vec<Row>) -> Vec<Row> {
    let mut out = vec![];
    for r in old.into_iter().chain(new) {
        put(&mut out, r, |a: &Row, b: &Row| py_eq(&a.id, &b.id));
    }
    out
}

/// `merge_benchmark_report`: the new runs put into those of the report
/// `existing`. A case replaces the one with its id, live in the block of its
/// model and context mode.
pub fn merge_report(existing: &str, offline: &Offline, live: Option<&Live>) -> (Option<Offline>, Option<Live>) {
    let (old_offline, old_live) = parse_markdown(existing);
    let mut merged = offline.clone();
    if let Some(old) = old_offline {
        merged.rows = merge_rows(old.rows, merged.rows);
    }
    let Some(old) = old_live else { return (Some(merged), live.cloned()) };
    let new = live.cloned().unwrap_or_default();
    let mut models: Vec<Block> = vec![];
    let same = |a: &Block, b: &Block| a.model == b.model && a.context_mode == b.context_mode;
    for b in old.models {
        put(&mut models, b, same);
    }
    for mut b in new.models {
        if let Some(old) = models.iter_mut().find(|x| same(x, &b)) {
            b.rows = merge_rows(std::mem::take(&mut old.rows), b.rows);
        }
        put(&mut models, b, same);
    }
    let mut context_modes = name_blocks(&mut models);
    context_modes.sort_by_key(|m| mode_rank(m));
    (Some(merged), Some(Live { run_id: new.run_id, context_modes, models }))
}
