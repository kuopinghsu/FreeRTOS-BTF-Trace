//! The command line (`cli.py`): `btf-viewer report …`, `compare …` and so
//! on, without a window. Parity: `tools/cli_parity.sh`.
//!
//! * `args` — the options, from `spec.json` (`tools/gen_cli_spec.py`)
//! * `report` — `report` and `workspace`
//! * `snapshot` — the picture `snapshot` asks for; the app draws it
//! * `gate` — `analyze` and `verify`, with the rules in `verify`
pub mod args;
mod gate;
mod report;
pub mod snapshot;
#[cfg(test)]
mod tests;
mod verify;

use crate::ai::benchmark::{run_ai_test, AiTestArgs};
use crate::ai::pyjson::{dumps, Opts};
use crate::ai::settings::AiSettingsMap;
use crate::compare::cli::{abspath, load_trace, output_paths, resolve_compare_traces, validate_range_pair};
use crate::compare::pyfmt::fixed;
use crate::evidence_package::trace_summary_json;
use crate::export::{os_error, perfetto, slice};
use crate::io::{split_zip_member_path, trace_display_name};
use crate::notebook::py::sort_keys_deep;
use crate::stats::common::ft;
use crate::stats::csv::sanitize;
use crate::stats::overview::tick_health_report;
use crate::BtfTrace;
use args::{Args, Stop, SPEC};
use serde_json::{json, Value};
use std::fmt::Display;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

/// What the commands need from the app.
pub trait Host {
    /// The `[ai]` settings of the app (`analyze --ai`).
    fn ai_settings(&self) -> AiSettingsMap;
    /// The sans and monospace font of the HTML report.
    fn fonts(&self) -> (String, String);
    /// `snapshot`: draws the picture and saves it.
    fn snapshot(&self, t: Arc<BtfTrace>, shot: &snapshot::Shot) -> Result<(), String>;
}

/// Where a command writes.
pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// A closed pipe is no reason to fail.
impl Io<'_> {
    pub fn raw(&mut self, text: &str) {
        let _ = self.out.write_all(text.as_bytes());
    }

    pub fn say(&mut self, line: impl Display) {
        let _ = writeln!(self.out, "{line}");
    }

    pub fn warn(&mut self, line: impl Display) {
        let _ = writeln!(self.err, "{line}");
    }
}

/// Exit code and message of a command that could not do its work.
#[derive(Debug)]
pub struct Fail(pub i32, pub String);

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail(1, message)
    }
}

/// A command's exit code.
pub type Run = Result<i32, Fail>;

/// What the arguments of the app ask for.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Open the window with these files (none: the last session).
    Window(Vec<String>),
    /// A command ran; the exit code.
    Done(i32),
}

/// `main()` up to the point where the window opens.
pub fn run(argv: &[String], host: &dyn Host, io: &mut Io) -> Request {
    let is_help = |a: &str| a == "-h" || a == "--help";
    match argv.first() {
        Some(a) if argv.len() == 1 && is_help(a) => {
            io.raw(&SPEC.help);
            Request::Done(0)
        }
        Some(name) if SPEC.commands.contains_key(name) => Request::Done(command(name, &argv[1..], host, io)),
        Some(a) if a.starts_with('-') => {
            io.raw(&SPEC.help);
            io.warn(format!("\nerror: unrecognized arguments: {}", argv.join(" ")));
            Request::Done(2)
        }
        _ => Request::Window(window_paths(argv, io)),
    }
}

/// The dataset next to the sources: looked for from the folder one is in, and
/// from that of the app, upwards.
fn ai_dataset() -> String {
    let starts = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    let dirs = starts.iter().flatten().flat_map(|p| p.ancestors());
    let mut tries = dirs.flat_map(|d| [d.join("tests/ai"), d.join("BTFViewer/tests/ai")]);
    tries.find(|p| p.join("dataset.json").is_file()).map_or("tests/ai".into(), |p| p.to_string_lossy().into_owned())
}

fn ai_test(a: &Args, io: &mut Io) -> i32 {
    let s = |dest| a.str(dest).to_string();
    let args = AiTestArgs {
        dataset: a.get("dataset").map(String::from),
        fail_under: a.int("fail_under"),
        config: s("config"),
        models: s("models"),
        only_cases: s("only_cases"),
        base_url: s("base_url"),
        insecure: a.flag("insecure"),
        output: s("output"),
        replace_report: a.flag("replace_report"),
        context_mode: s("context_mode"),
        compare_context: a.flag("compare_context"),
    };
    run_ai_test(&args, &ai_dataset(), io.out, io.err)
}

fn command(name: &str, argv: &[String], host: &dyn Host, io: &mut Io) -> i32 {
    let cmd = &SPEC.commands[name];
    let a = match args::parse(cmd, argv) {
        Ok(a) => a,
        Err(Stop::Help) => {
            io.raw(&cmd.help);
            return 0;
        }
        Err(Stop::Metrics) => {
            io.say(verify::supported_metrics().join("\n"));
            return 0;
        }
        Err(Stop::Usage(text)) => {
            let _ = io.err.write_all(cmd.usage.as_bytes());
            io.warn(format!("{} {name}: error: {text}", SPEC.prog));
            return 2;
        }
    };
    let done = match name {
        "report" => report::report(&a, host, io),
        "workspace" => report::workspace(&a, io),
        "compare" => compare(&a, io),
        "analyze" => gate::analyze(&a, host, io),
        "verify" => gate::verify(&a, io),
        "info" => info(&a, io),
        "migrations" => migrations(&a, io),
        "perfetto" => perfetto(&a, io),
        "slice" => cut(&a, io),
        "snapshot" => snapshot::snapshot(&a, host, io),
        "ai-test" => Ok(ai_test(&a, io)),
        _ => unreachable!("{name} has no code"),
    };
    done.unwrap_or_else(|Fail(code, text)| {
        io.warn(text);
        code
    })
}

/// `_cli_gui_trace_paths`: the files that exist, each once.
fn window_paths(argv: &[String], io: &mut Io) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for a in argv.iter().filter(|a| !a.starts_with('-')) {
        let path = abspath(a);
        if !Path::new(&path).is_file() {
            io.warn(format!("warning: trace file not found, skipping: {a}"));
        } else if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// `json.dumps(v, indent=2, sort_keys=True)`
fn json_text(v: &Value) -> String {
    dumps(&sort_keys_deep(v), Opts { indent: Some(2), ..Opts::DEFAULT })
}

fn write_file(path: &str, data: impl AsRef<[u8]>) -> Result<(), Fail> {
    std::fs::write(path, data).map_err(|e| Fail(1, format!("error: {}", os_error(&e, path))))
}

/// `--lo` and `--hi` of `report` and `perfetto`.
fn lo_hi(a: &Args) -> Result<Option<(i64, i64)>, Fail> {
    match (a.int("lo"), a.int("hi")) {
        (None, None) => Ok(None),
        (Some(lo), Some(hi)) if hi > lo => Ok(Some((lo, hi))),
        (Some(_), Some(_)) => Err(Fail(1, "error: --hi must be greater than --lo".into())),
        _ => Err(Fail(1, "error: --lo and --hi must be given together".into())),
    }
}

/// `_cli_validate_range_pair` for the options `lo` and `hi`.
fn pair(a: &Args, lo: &str, hi: &str, label: &str) -> Result<(Option<i64>, Option<i64>), String> {
    let suffix = lo.trim_start_matches("lo").replace('_', "-");
    let (lo, hi) = (a.int(lo), a.int(hi));
    validate_range_pair(lo, hi, label, &suffix).map_or(Ok((lo, hi)), Err)
}

/// `_trace_info_payload`
fn info_payload(t: &BtfTrace, path: &str, lo: Option<i64>, hi: Option<i64>) -> Value {
    let snap = trace_summary_json(t, lo, hi);
    let tick = tick_health_report(t, lo, hi);
    let time = |k: &str| ft(snap[k].as_f64().unwrap_or(0.0), &t.time_scale);
    json!({
        "file": path,
        "meta": t.meta,
        "time_scale": t.time_scale,
        "time_min": t.time_min,
        "time_max": t.time_max,
        "span_ns": snap["span_ns"],
        "span": time("span_ns"),
        "cores": t.core_names,
        "multi_core": t.is_multi_core(),
        "scope": lo.zip(hi).map(|(lo, hi)| json!({"lo": lo, "hi": hi})),
        "summary": {
            "tasks": snap["tasks"],
            "segments": snap["segments"],
            "sti_events": snap["sti_events"],
            "context_switches": snap["context_switches"],
            "core_gap_avg": time("gap_avg_ns"),
            "core_gap_max": time("gap_max_ns"),
            "migrations": snap["migrations"],
            "migrated_tasks": snap["migrated_tasks"],
        },
        "instrumentation": {
            "priority": t.has_priority_instrumentation,
            "sync_objects": t.has_sync_object_instrumentation,
            "intervals": !t.interval_ids.is_empty(),
            "tags": !t.tag_channels.is_empty(),
        },
        "tick_health": {
            "expected_period": tick.expected_period,
            "expected_period_source": tick.expected_period_source,
            "tick_count": tick.tick_count,
            "avg_period": tick.avg_period,
            "max_gap": tick.max_gap,
            "large_gaps": tick.large_gaps.iter().map(|g| json!([g.start, g.end, g.gap, g.missed])).collect::<Vec<_>>(),
            "missed_estimate": tick.missed_estimate,
            "health": tick.health,
            "is_tickless": tick.is_tickless,
            "tick_deltas": tick.tick_deltas,
            "tick_cv": tick.tick_cv,
        },
    })
}

fn info(a: &Args, io: &mut Io) -> Run {
    let path = abspath(a.str("trace"));
    let (lo, hi) = pair(a, "lo", "hi", "range")?;
    let t = load_trace(&path)?;
    let p = info_payload(&t, &path, lo, hi);
    if a.flag("json") {
        io.say(json_text(&p));
        return Ok(0);
    }
    let time = |v: i64| ft(v as f64, &t.time_scale);
    let (s, inst, tick) = (&p["summary"], &p["instrumentation"], &p["tick_health"]);
    let text = |v: &Value| crate::ai::pyjson::py_str(v);
    io.say(format!("File: {path}"));
    io.say(format!("Span: {}  ({} … {} {})", text(&p["span"]), t.time_min, t.time_max, t.time_scale));
    if let (Some(lo), Some(hi)) = (lo, hi) {
        io.say(format!("Scope: {} … {}  ({})", time(lo), time(hi), time(hi - lo)));
    }
    let cores = if t.core_names.is_empty() { "—".into() } else { t.core_names.join(", ") };
    io.say(format!("Cores ({}): {cores}", t.core_names.len()));
    io.say(format!("Tasks: {}  Segments: {}  STI events: {}", s["tasks"], s["segments"], s["sti_events"]));
    let (avg, max) = (text(&s["core_gap_avg"]), text(&s["core_gap_max"]));
    io.say(format!("Context switches: {}  Core gap avg/max: {avg} / {max}", s["context_switches"]));
    io.say(format!("Migrations: {}  Migrated tasks: {}", s["migrations"], s["migrated_tasks"]));
    let has = |k: &str| text(&inst[k]);
    io.say(format!("Instrumentation: priority={}  sync={}  intervals={}", has("priority"), has("sync_objects"), has("intervals")));
    if tick["tick_count"] != 0 {
        io.say(format!("TICK health: {}  ({})  ticks={}  CV={}%",
        text(&tick["health"]).to_uppercase(),
        if tick["is_tickless"] == true { "TICKLESS" } else { "TICK" },
        tick["tick_count"],
        fixed(tick["tick_cv"].as_f64().unwrap_or(0.0) * 100.0, 2)));
    }
    Ok(0)
}

/// `_build_migrations_csv`
fn migrations_csv(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> String {
    let mut out = String::from("Task,Migrations,Migr rate,Avg dwell,Core count,Primary core,Primary %,Ping-pong,STI near,Avg gap after,Avg gap other\n");
    let cell = |s: &str| crate::compare::export::quote(&crate::stats::common::trim_time_pad(&sanitize(s)));
    for r in crate::stats::sched::migration_rows_in(t, lo, hi) {
        let row = [
            cell(&r.name),
            r.n_mig.to_string(),
            cell(&r.migr_rate),
            cell(&r.avg_dwell),
            r.n_cores.to_string(),
            cell(&r.primary),
            fixed(r.primary_pct, 1),
            r.ping_pong.to_string(),
            r.sti_near.to_string(),
            cell(&r.avg_gap_after),
            cell(&r.avg_gap_other),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

fn migrations(a: &Args, io: &mut Io) -> Run {
    let (lo, hi) = pair(a, "lo", "hi", "range")?;
    let t = load_trace(&abspath(a.str("trace")))?;
    let text = migrations_csv(&t, lo, hi);
    let out = a.str("output");
    if out.is_empty() || out == "-" {
        io.raw(&text);
        return Ok(0);
    }
    write_file(out, format!("\u{feff}{text}"))?;
    io.say(out);
    Ok(0)
}

fn perfetto(a: &Args, io: &mut Io) -> Run {
    let range = lo_hi(a)?;
    let t = load_trace(&abspath(a.str("trace")))?;
    let out = abspath(a.str("output"));
    let text = perfetto::perfetto_json(&t, range, None).map_err(|e| format!("error: {e}"))?;
    write_file(&out, text)?;
    io.say(out);
    Ok(0)
}

fn cut(a: &Args, io: &mut Io) -> Run {
    let path = crate::compare::cli::normalize_open_path(&abspath(a.str("trace")));
    let file = split_zip_member_path(&path).0;
    if !Path::new(file).is_file() {
        return Err(Fail(1, format!("error: trace file not found: {file}")));
    }
    let (lo, hi) = (a.int("lo").unwrap_or(0), a.int("hi").unwrap_or(0));
    if hi <= lo {
        return Err(Fail(1, "error: --hi must be greater than --lo".into()));
    }
    let out = abspath(a.str("output"));
    let trace = load_trace(&path)?;
    let (mut text, _) = slice::filter_file(&path, lo, hi, Some(&trace)).map_err(|e| format!("error: {e}"))?;
    if text.trim().is_empty() {
        text = slice::reconstruct(&trace, lo, hi).0;
    }
    slice::write_text(&text, Path::new(&out)).map_err(|e| format!("error: {}", os_error(&e, &out)))?;
    io.say(out);
    Ok(0)
}

/// `_cli_dual_ranges`: the scope of trace A and of trace B.
type Range = (Option<i64>, Option<i64>);
fn dual_ranges(a: &Args) -> Result<(Range, Range), String> {
    let any = |names: [&str; 2]| names.iter().any(|n| a.get(n).is_some());
    if !any(["lo", "hi"]) {
        return Ok((pair(a, "lo_a", "hi_a", "lo-a/hi-a")?, pair(a, "lo_b", "hi_b", "lo-b/hi-b")?));
    }
    if any(["lo_a", "hi_a"]) || any(["lo_b", "hi_b"]) {
        return Err("error: use either --lo/--hi (both traces) or --lo-a/--hi-a / --lo-b/--hi-b".into());
    }
    let r = pair(a, "lo", "hi", "range")?;
    Ok((r, r))
}

fn compare(a: &Args, io: &mut Io) -> Run {
    let ((lo_a, hi_a), (lo_b, hi_b)) = dual_ranges(a)?;
    let (path_a, path_b) = resolve_compare_traces(a.list("traces"))?;
    let (t_a, t_b) = load_two(&path_a, &path_b)?;
    let name = |opt: &str, path: &str| Some(a.str(opt)).filter(|s| !s.is_empty()).map_or_else(|| trace_display_name(path), str::to_string);
    let (name_a, name_b) = (name("name_a", &path_a), name("name_b", &path_b));
    let scoped = lo_a.is_some() || lo_b.is_some();
    let tables = crate::compare::build_trace_compare_rows(&t_a, &t_b, lo_a, hi_a, lo_b, hi_b, &Default::default(), None, None);
    let p = output_paths(a.str("output"), a.get("format"));
    for (path, html) in [(&p.html, true), (&p.csv, false)] {
        let Some(path) = path else { continue };
        if html {
            write_file(path, crate::compare::build_compare_html(&name_a, &name_b, scoped, &tables))?;
        } else {
            write_file(path, format!("\u{feff}{}", crate::compare::build_compare_csv(&name_a, &name_b, scoped, &tables, None)))?;
        }
    }
    for path in [p.html, p.csv].into_iter().flatten() {
        io.say(path);
    }
    Ok(0)
}

/// Both traces at once; an error of the first one comes first.
fn load_two(a: &str, b: &str) -> Result<(BtfTrace, BtfTrace), String> {
    std::thread::scope(|s| {
        let b = s.spawn(|| load_trace(b));
        let a = load_trace(a)?;
        Ok((a, b.join().unwrap_or_else(|_| Err("error: failed to parse the second trace".into()))?))
    })
}
