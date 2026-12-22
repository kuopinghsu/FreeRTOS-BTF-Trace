//! `snapshot`: what to draw, from the options. The app draws it
//! ([`Host::snapshot`]), since that takes its windows.
use super::args::Args;
use super::{pair, Fail, Host, Io, Run};
use crate::compare::pyfmt::str_repr;
use crate::compare::cli::{abspath, load_trace};
use crate::names::task_display_name;
use crate::plot::{PlotRequest, PAIR_PLOT_KEY_SEP};
use crate::BtfTrace;
use std::sync::Arc;

/// The picture asked for.
#[derive(Debug, PartialEq)]
pub struct Shot {
    pub view: View,
    pub range: Option<(i64, i64)>,
    /// Size of the timeline, or of the window the picture is of.
    pub size: (u32, u32),
    pub dark: bool,
    pub svg: bool,
    pub path: String,
}

#[derive(Debug, PartialEq)]
pub enum View {
    /// `task` is a merge key.
    Timeline { task: Option<String>, cores: bool, cpu_load: bool },
    /// `drill`: the path's row and, unless its peak, the time bin.
    Inspector { chord: bool, drill: Option<(i64, Option<i64>)> },
    /// `none` is the error for a plot without a point.
    Plot { req: PlotRequest, none: String },
}

/// `_cli_snapshot_run`
pub(super) fn snapshot(a: &Args, host: &dyn Host, io: &mut Io) -> Run {
    let (lo, hi) = pair(a, "lo", "hi", "range")?;
    if ["width", "height"].iter().any(|k| a.int(k).is_some_and(|v| v < 0)) {
        return Err(Fail(1, "error: --width and --height must be positive".into()));
    }
    let t = load_trace(&abspath(a.str("trace")))?;
    let shot = shot(a, &t, lo.zip(hi), io)?;
    host.snapshot(Arc::new(t), &shot).map_err(|e| format!("error: {e}"))?;
    io.say(&shot.path);
    Ok(0)
}

fn shot(a: &Args, t: &BtfTrace, range: Option<(i64, i64)>, io: &mut Io) -> Result<Shot, Fail> {
    let kind = a.str("view");
    if kind != "timeline" {
        if a.str("view_mode") != "task" {
            io.warn(format!("warning: --view-mode is ignored for --view {kind}"));
        }
        if a.flag("cpu_load") {
            io.warn(format!("warning: --cpu-load is ignored for --view {kind}"));
        }
    }
    let cores = a.str("view_mode") == "core";
    let (view, (w, h), least) = match kind {
        "timeline" => (timeline(a, t, io)?, (1600, if cores { 1100 } else { 900 }), (1, 1)),
        "plot" => (plot(a, t, io)?, (820, 620), (500, 400)),
        _ => (inspector(a, t, io)?, (1000, 680), (960, 560)),
    };
    let px = |opt: &str, default: i64, least: i64| a.int(opt).filter(|v| *v != 0).unwrap_or(default).clamp(least, 16384) as u32;
    let (svg, path) = output_path(a.str("output"), a.get("format"));
    let size = (px("width", w, least.0), px("height", h, least.1));
    Ok(Shot { view, range, size, dark: a.str("theme") != "light", svg, path })
}

/// `_cli_snapshot_output_path`: whether it is an SVG file, and its path.
fn output_path(output: &str, format: Option<&str>) -> (bool, String) {
    let low = output.to_lowercase();
    let svg = format.map_or(low.ends_with(".svg"), |f| f == "svg");
    let ext = if svg { ".svg" } else { ".png" };
    (svg, if low.ends_with(ext) { output.into() } else { format!("{output}{ext}") })
}

fn timeline(a: &Args, t: &BtfTrace, io: &mut Io) -> Result<View, String> {
    if a.get("metric").is_some() {
        io.warn("warning: --metric is ignored for --view timeline");
    }
    let task = Some(a.str("task")).filter(|s| !s.is_empty()).map(|s| task(t, s)).transpose()?;
    Ok(View::Timeline { task, cores: a.str("view_mode") == "core", cpu_load: a.flag("cpu_load") })
}

fn inspector(a: &Args, t: &BtfTrace, io: &mut Io) -> Result<View, String> {
    if a.get("metric").is_some() {
        io.warn("warning: --metric is ignored for --view heatmap/chord");
    }
    if !a.str("task").is_empty() {
        return Err("error: --task is not supported for --view heatmap/chord".into());
    }
    if !t.is_multi_core() {
        return Err("error: --view heatmap/chord requires a multi-core trace (2+ cores)".into());
    }
    let (row, bin) = (a.int("drill_row"), a.int("drill_bin"));
    if bin.is_some() && row.is_none() {
        return Err("error: --drill-bin requires --drill-row".into());
    }
    Ok(View::Inspector { chord: a.str("view") == "chord", drill: row.map(|r| (r, bin)) })
}

/// `_cli_snapshot_plot`
fn plot(a: &Args, t: &BtfTrace, io: &mut Io) -> Result<View, String> {
    let has = |opt: &str| !a.str(opt).is_empty();
    let metric = a.get("metric").ok_or("error: --metric is required for --view plot")?;
    let needs = |opts: &str| format!("error: {opts} required for --metric {metric}");
    // The option that names what is plotted, and that `--task` is not it.
    let mut no_task = None;
    let mk = match metric {
        "tick" if has("task") => return Err("error: --task is not used with --metric tick (trace-wide)".into()),
        "tick" => "__tick_dist__".into(),
        "interval" if !has("interval_id") => return Err(needs("--interval-id is")),
        "interval" => interval(t, a.str("interval_id"))?,
        "tag" | "tag_interval" if !has("channel") => return Err(needs("--channel is")),
        "tag" | "tag_interval" => channel(t, a.str("channel"))?,
        "pair_gap" | "pair_rate" => {
            if !has("from_core") || !has("to_core") {
                return Err(needs("--from-core and --to-core are"));
            }
            let end = |dest: &str, opt: &str| core(t, a.str(dest)).map_err(|e| e.replacen("matches", &format!("matches {opt}"), 1));
            no_task = Some("pair_gap/pair_rate");
            format!("{}{PAIR_PLOT_KEY_SEP}{}", end("from_core", "--from-core")?, end("to_core", "--to-core")?)
        }
        "switch_overhead" if !has("core") => return Err(needs("--core is")),
        "switch_overhead" => {
            no_task = Some("switch_overhead (use --core)");
            core(t, a.str("core"))?
        }
        "irq_latency" => {
            let irq = a.int("irq").filter(|_| has("core")).ok_or_else(|| needs("--core and --irq are"))?;
            no_task = Some("irq_latency (use --core and --irq)");
            format!("{}|{irq}", core(t, a.str("core"))?)
        }
        "concurrency" => {
            no_task = Some("concurrency (use --active-cores)");
            match a.int("active_cores") {
                None => return Err(needs("--active-cores is")),
                Some(n) if n < 0 => return Err("error: --active-cores must be >= 0".into()),
                Some(n) => n.to_string(),
            }
        }
        _ if !has("task") => return Err(needs("--task is")),
        _ => {
            let mk = task(t, a.str("task"))?;
            for (dest, text) in [("interval_id", "--interval-id is only used with --metric interval"), ("channel", "--channel is only used with --metric tag/tag_interval")] {
                if has(dest) {
                    io.warn(format!("warning: {text}"));
                }
            }
            mk
        }
    };
    match metric {
        "interval" => no_task = Some("interval (use --interval-id)"),
        "tag" | "tag_interval" => no_task = Some("tag/tag_interval (use --channel)"),
        _ => {}
    }
    if let Some(of) = no_task.filter(|_| has("task")) {
        io.warn(format!("warning: --task is not used with --metric {of}"));
    }
    let pair = metric.starts_with("pair_");
    for (unused, text) in [
        (!pair && (has("from_core") || has("to_core")), "--from-core/--to-core are only used with --metric pair_gap/pair_rate"),
        (!matches!(metric, "switch_overhead" | "irq_latency") && has("core"), "--core is only used with --metric switch_overhead or irq_latency"),
        (metric != "irq_latency" && a.int("irq").is_some(), "--irq is only used with --metric irq_latency"),
        (metric != "concurrency" && a.int("active_cores").is_some(), "--active-cores is only used with --metric concurrency"),
        (metric != "preempt" && has("preemptor"), "--preemptor is only used with --metric preempt"),
    ] {
        if unused {
            io.warn(format!("warning: {text}"));
        }
    }
    let mut req = PlotRequest { kind: metric.into(), mk, ..Default::default() };
    if metric == "preempt" {
        if !has("preemptor") {
            return Err(needs("--preemptor is"));
        }
        let by = task(t, a.str("preemptor"))?;
        req.preemptor = Some(name(t, &by));
    }
    let or_na = |dest: &str| if has(dest) { a.str(dest) } else { "n/a" }.to_string();
    let what = match metric {
        "switch_overhead" => or_na("core"),
        "irq_latency" => format!("{} irq={}", or_na("core"), a.int("irq").unwrap_or(0)),
        "concurrency" => format!("active-cores={}", a.int("active_cores").unwrap_or(0)),
        _ if pair => format!("{}→{}", a.str("from_core"), a.str("to_core")),
        _ => or_na("task"),
    };
    Ok(View::Plot { req, none: format!("no data to plot for --metric {metric} ({what})") })
}

fn name(t: &BtfTrace, mk: &str) -> String {
    task_display_name(t.task_repr.get(mk).map_or(mk, |s| s))
}

/// The first 20 of `all`.
fn sample<'a>(all: impl ExactSizeIterator<Item = impl AsRef<str> + 'a>, none: &str) -> String {
    let more = if all.len() > 20 { ", ..." } else { "" };
    let names: Vec<_> = all.take(20).map(|s| s.as_ref().to_string()).collect();
    format!("{}{more}", if names.is_empty() { none.into() } else { names.join(", ") })
}

/// `_cli_resolve_task`: the merge key of the task called `what`: its name as
/// shown, its key, or, when no other task has it, its name without the id.
fn task(t: &BtfTrace, what: &str) -> Result<String, String> {
    let needle = what.trim().to_lowercase();
    let is = |s: &str| s.to_lowercase() == needle;
    let (mut exact, mut bare) = (vec![], vec![]);
    for mk in &t.tasks {
        let shown = name(t, mk);
        if is(&shown) || is(mk) || t.task_repr.get(mk).is_some_and(|raw| is(raw)) {
            exact.push(mk);
        } else if is(shown.split('[').next().unwrap_or("").trim()) {
            bare.push(mk);
        }
    }
    let found = if exact.is_empty() { bare } else { exact };
    let what = str_repr(what);
    match found[..] {
        [] => Err(format!("error: no task matches --task {what}. Available: {}", sample(t.tasks.iter().map(|mk| name(t, mk)), ""))),
        [one] => Ok(one.clone()),
        _ => Err(format!("error: --task {what} is ambiguous, matches: {}", found.iter().map(|mk| name(t, mk)).collect::<Vec<_>>().join(", "))),
    }
}

/// `_cli_resolve_interval_id`
fn interval(t: &BtfTrace, what: &str) -> Result<String, String> {
    let needle = what.trim();
    t.interval_ids.iter().find(|id| *id == needle).cloned().ok_or_else(|| {
        let all = sample(t.interval_ids.iter(), "(none — trace has no interval markers)");
        format!("error: no interval matches --interval-id {}. Available: {all}", str_repr(what))
    })
}

/// `_cli_resolve_tag_channel`: `tag0_event`, or `0` for short.
fn channel(t: &BtfTrace, what: &str) -> Result<String, String> {
    let needle = what.trim().to_lowercase();
    let find = |name: &str| t.tag_channels.iter().find(|ch| ch.to_lowercase() == name || *ch == name).cloned();
    find(&needle).or_else(|| find(&format!("tag{needle}_event"))).ok_or_else(|| {
        let all = sample(t.tag_channels.iter(), "(none — trace has no tag channels)");
        format!("error: no tag channel matches --channel {}. Available: {all}", str_repr(what))
    })
}

/// `_cli_resolve_core`: `Core_0`, or `0` for short.
fn core(t: &BtfTrace, what: &str) -> Result<String, String> {
    let needle = what.trim();
    let find = |name: &str| t.core_names.iter().find(|c| *c == name).cloned();
    let number = !needle.is_empty() && needle.bytes().all(|b| b.is_ascii_digit());
    let any_case = || {
        let mut same = t.core_names.iter().filter(|c| c.to_lowercase() == needle.to_lowercase());
        same.next().filter(|_| same.next().is_none()).cloned()
    };
    find(needle).or_else(|| find(&format!("Core_{needle}")).filter(|_| number)).or_else(any_case).ok_or_else(|| {
        format!("error: no core matches {}. Available: {}", str_repr(what), sample(t.core_names.iter(), "(none)"))
    })
}
