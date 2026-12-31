//! Metrics plot data: the points behind the Statistics "plot dialog"
//! (`_StatsPanel._build_plot_points` + `_MetricsPlotDialog`), the click
//! payloads and annotation notes, and the histogram model.
//!
//! Layout:
//! - `mod.rs`  — shared types, dispatch, payload → mark / endpoints / note.
//! - `tasks.rs` — task metrics: exec, block, inter, response, dispatch,
//!   activation, ready_gap, preempt, mig_dwell/mig_rate/mig_gap,
//!   pair_gap/pair_rate.
//! - `misc.rs` — everything else: tick, interval, tag, tag_interval,
//!   priority, switch_overhead, irq_latency, concurrency, idle, sync_hold,
//!   mutex_wait; tag value helpers (labels, formatting, axis transforms).
//! - `hist.rs` — `_hist_build_model` and the scatter reference statistics.
//!
//! Parity: `tools/plot_parity.sh` compares every builder against Python.

pub mod hist;
pub mod misc;
pub mod tasks;

use crate::model::{BtfTrace, PriorityEpisode};
use crate::stats::StatsCtx;
use crate::timefmt::format_time;
use serde::Serialize;

pub use tasks::{seg_payload, PAIR_PLOT_KEY_SEP};

/// What a plot point refers to: the Python payload object.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Payload {
    /// `None`: not clickable (except kinds in [`clickable_without_payload`]).
    None,
    /// `TaskSegment` — `_scroll_to_segment`.
    Segment {
        task: String,
        start: i64,
        end: i64,
        core: String,
    },
    /// `MigrationEvent`.
    Migration {
        ns: i64,
        merge_key: String,
        from_core: String,
        to_core: String,
    },
    /// `IntervalInstance` — `_scroll_to_interval`.
    Interval {
        id: String,
        start_ns: i64,
        stop_ns: i64,
        start_core: String,
        stop_core: String,
    },
    /// `TagSample` — `_scroll_to_tag_sample`.
    Tag {
        channel: String,
        time_ns: i64,
        core: String,
    },
    /// `PriorityEpisode` — `_scroll_to_priority_episode`; marks both ends.
    Priority(PriorityEpisode),
    /// `SyncIssueRef` — `_scroll_to_sync_issue`.
    SyncIssue { time_ns: i64, core: String },
    /// A mutex wait (a dict in Python): what was waited for.
    Wait { object: String },
    /// Any other object (a hold dict, an int marker time, …).
    /// `class` is the Python type name (`dict`, `int`, …); `ends` is
    /// `(start_ns, stop_ns)` when the dict carries both keys
    /// (`_plot_point_endpoints`), which makes a click zoom to that span and
    /// annotate both ends.
    Other {
        class: &'static str,
        ends: Option<(i64, i64)>,
    },
}

/// One `(x_ns, y_value, payload[, color])` tuple.
#[derive(Clone, Debug, Serialize)]
pub struct PlotPoint {
    /// Trace time (native units).
    pub x: i64,
    /// Metric value: native time units for time kinds, the tag value for `tag`.
    pub y: f64,
    pub payload: Payload,
    /// Per-point colour override (`0xRRGGBB`), e.g. priority inversion red.
    pub color: Option<u32>,
}

/// The plot's base colour, resolved by the viewer's theme.
#[derive(Clone, Debug, Serialize)]
pub enum PlotColor {
    /// `_task_color(raw task name)`.
    Task(String),
    /// `_core_color(core)`.
    Core(String),
    /// `_interval_color(id)`.
    Interval(String),
    /// `_tag_color(channel)`.
    Tag(String),
    /// A fixed colour.
    Hex(u32),
}

/// What to plot: `kind` plus the Python arguments around `mk`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlotRequest {
    pub kind: String,
    /// The `mk` argument of `_build_plot_points` (merge key, core, pair key,
    /// interval id, tag channel, sync object key, active-core count…).
    pub mk: String,
    /// `_plot_preemptor` (display name) for `preempt`; `None` = pick the top one.
    pub preemptor: Option<String>,
    /// `_plot_interval_id` for `interval` (defaults to `mk`).
    pub interval_id: Option<String>,
    /// `_plot_mutex_object` for `mutex_wait`.
    pub mutex_object: Option<String>,
}

impl PlotRequest {
    /// Decode a Statistics panel `Plot { kind, key }` action. `preempt` and
    /// `mutex_wait` keys are `"mk|preemptor"` / `"mk|object"`.
    pub fn from_action(kind: &str, key: &str) -> Self {
        let mut r = PlotRequest {
            kind: kind.to_string(),
            mk: key.to_string(),
            ..Default::default()
        };
        match kind {
            "preempt" => {
                if let Some((mk, pre)) = key.rsplit_once('|') {
                    r.mk = mk.to_string();
                    r.preemptor = (!pre.is_empty()).then(|| pre.to_string());
                }
            }
            "mutex_wait" => {
                if let Some((mk, obj)) = key.rsplit_once('|') {
                    r.mk = mk.to_string();
                    r.mutex_object = Some(obj.to_string());
                }
            }
            "interval" => r.interval_id = Some(key.to_string()),
            _ => {}
        }
        r
    }
}

/// `(title, points, color)` plus the request it answers.
#[derive(Clone, Debug, Serialize)]
pub struct PlotData {
    pub kind: String,
    pub mk: String,
    pub title: String,
    pub color: PlotColor,
    pub points: Vec<PlotPoint>,
    /// `preempt`: the preemptor actually plotted (auto-picked when the
    /// request had none) — `_plot_preemptor` after the build.
    pub preemptor: Option<String>,
}

/// `_build_plot_points`: `None` when there is nothing to plot. The title has
/// no scope suffix (the panel's `_scope_suffix()` is empty).
pub fn build(cx: &StatsCtx, req: &PlotRequest) -> Option<PlotData> {
    let kind = req.kind.as_str();
    let data = match kind {
        "exec" | "block" | "inter" | "response" | "dispatch" | "activation" | "ready_gap"
        | "preempt" | "mig_dwell" | "mig_rate" | "mig_gap" | "pair_gap" | "pair_rate" => {
            tasks::build(cx, req)
        }
        _ => misc::build(cx, req),
    }?;
    Some(data)
}

/// `_open_plot` refuses an empty plot (`if not pts: return`).
pub fn build_nonempty(cx: &StatsCtx, req: &PlotRequest) -> Option<PlotData> {
    build(cx, req).filter(|d| !d.points.is_empty())
}

/// `y_as_time = kind not in ("tag",)`.
pub fn y_as_time(kind: &str) -> bool {
    kind != "tag"
}

/// `_open_plot`'s `show_variability` kinds (mean ± σ band).
pub fn show_variability(kind: &str) -> bool {
    matches!(
        kind,
        "exec"
            | "block"
            | "inter"
            | "response"
            | "dispatch"
            | "switch_overhead"
            | "irq_latency"
            | "activation"
            | "ready_gap"
            | "idle"
            | "sync_hold"
            | "mutex_wait"
            | "concurrency"
    )
}

pub const MIG_TABS: &[(&str, &str)] = &[
    ("mig_dwell", "Dwell"),
    ("mig_rate", "Rate"),
    ("mig_gap", "Gap"),
];
pub const PAIR_TABS: &[(&str, &str)] = &[("pair_gap", "Gap"), ("pair_rate", "Rate")];
pub const TAG_TABS: &[(&str, &str)] = &[("tag", "Value"), ("tag_interval", "Interval")];

/// Metric tabs shown above the plot (`_MIG_PLOT_TABS` / `_PAIR_PLOT_TABS` /
/// `_TAG_PLOT_TABS`).
pub fn tabs(kind: &str) -> Option<&'static [(&'static str, &'static str)]> {
    if kind.starts_with("mig_") {
        Some(MIG_TABS)
    } else if kind.starts_with("pair_") {
        Some(PAIR_TABS)
    } else if kind == "tag" || kind == "tag_interval" {
        Some(TAG_TABS)
    } else {
        None
    }
}

/// `_plot_scope_banner`: `(is_scoped, badge, detail)`.
pub fn scope_banner(cx: &StatsCtx) -> (bool, String, String) {
    match (cx.lo, cx.hi) {
        (Some(lo), Some(hi)) => {
            let ts = cx.ts();
            let f = |v: i64| format_time(v as f64, ts, 3);
            (
                true,
                "Cursor range".into(),
                format!("C1–C{}: {} … {} ({})", cx.n_cur, f(lo), f(hi), f(hi - lo)),
            )
        }
        _ => (
            false,
            "Full trace".into(),
            "Not limited to cursors — all slices in the loaded trace".into(),
        ),
    }
}

/// `_on_plot_scatter_click`: a point without a payload is ignored except for
/// these kinds.
pub fn clickable_without_payload(kind: &str) -> bool {
    matches!(kind, "tick" | "switch_overhead" | "concurrency")
}

pub fn is_clickable(kind: &str, p: &PlotPoint) -> bool {
    !matches!(p.payload, Payload::None) || clickable_without_payload(kind)
}

/// `_plot_point_mark_ns`.
pub fn mark_ns(p: &PlotPoint) -> i64 {
    match &p.payload {
        Payload::Interval { stop_ns, .. } => *stop_ns,
        Payload::Tag { time_ns, .. } => *time_ns,
        Payload::Priority(ep) => ep.stop_ns,
        Payload::SyncIssue { time_ns, .. } => *time_ns,
        Payload::Migration { ns, .. } => *ns,
        Payload::Segment { start, .. } => *start,
        _ => p.x,
    }
}

/// `_plot_point_endpoints`.
pub fn endpoints(p: &PlotPoint) -> Option<(i64, i64)> {
    match &p.payload {
        Payload::Priority(ep) => Some((ep.start_ns, ep.stop_ns)),
        Payload::Other { ends, .. } => *ends,
        _ => None,
    }
}

/// `_plot_point_endpoint_notes`.
pub fn endpoint_notes(note: &str) -> (String, String) {
    (format!("{note} — start"), format!("{note} — end"))
}

/// Python type name of a payload (parity dumps).
pub fn payload_class(p: &Payload) -> &'static str {
    match p {
        Payload::None => "NoneType",
        Payload::Segment { .. } => "TaskSegment",
        Payload::Migration { .. } => "MigrationEvent",
        Payload::Interval { .. } => "IntervalInstance",
        Payload::Tag { .. } => "TagSample",
        Payload::Priority(_) => "PriorityEpisode",
        Payload::SyncIssue { .. } => "SyncIssueRef",
        Payload::Wait { .. } => "dict",
        Payload::Other { class, .. } => class,
    }
}

fn task_name(t: &BtfTrace, mk: &str) -> String {
    crate::names::task_display_name(t.task_repr.get(mk).map(String::as_str).unwrap_or(mk))
}

/// `_format_plot_point_note(trace, kind, mk, preemptor, x_ns, y_ns, payload)`.
pub fn point_note(
    t: &BtfTrace,
    kind: &str,
    mk: &str,
    preemptor: Option<&str>,
    p: &PlotPoint,
) -> String {
    let ts = t.time_scale.as_str();
    let fmt = |v: f64| format_time(v, ts, 3);
    let (x, y) = (p.x as f64, p.y);
    match &p.payload {
        Payload::Interval {
            id,
            start_ns,
            stop_ns,
            ..
        } => {
            return format!(
                "Interval {id}: {} [{} – {}]",
                fmt(y),
                fmt(*start_ns as f64),
                fmt(*stop_ns as f64)
            );
        }
        Payload::Tag { channel, .. } => {
            let label = misc::tag_channel_label(channel, t);
            if kind == "tag_interval" {
                return format!("{label}: {} since previous sample at {}", fmt(y), fmt(x));
            }
            return format!("{label}: {} at {}", misc::format_tag_value(y), fmt(x));
        }
        Payload::Priority(ep) => {
            let tag = if ep.inversion_suspect {
                " · L/M/H"
            } else {
                ""
            };
            return format!(
                "{}: pri {}→{} — {} [{} – {}]{tag}",
                ep.task_label,
                ep.base_pri,
                ep.peak_pri,
                fmt(y),
                fmt(ep.start_ns as f64),
                fmt(ep.stop_ns as f64)
            );
        }
        Payload::Segment { task, core, .. } => {
            let name = if mk.is_empty() {
                crate::names::task_display_name(task)
            } else {
                task_name(t, mk)
            };
            match kind {
                "exec" => return format!("{name}: {} at {}", fmt(y), fmt(x)),
                "block" => return format!("{name}: {} blocked before {}", fmt(y), fmt(x)),
                "inter" => return format!("{name}: {} inter-arrival at {}", fmt(y), fmt(x)),
                "dispatch" => return format!("{name}: {} dispatch latency at {}", fmt(y), fmt(x)),
                "preempt" => {
                    let pre = preemptor.unwrap_or("?");
                    return format!("{name} ← {pre}: {} at {}", fmt(y), fmt(x));
                }
                "mig_dwell" => return format!("{name}: {} dwell on {core} at {}", fmt(y), fmt(x)),
                _ => {}
            }
        }
        Payload::Migration {
            ns,
            merge_key,
            from_core,
            to_core,
        } => {
            let name = if mk.is_empty() {
                crate::names::task_display_name(merge_key)
            } else {
                task_name(t, mk)
            };
            match kind {
                "mig_rate" => {
                    return format!("{name}: {} since previous migration at {}", fmt(y), fmt(x))
                }
                "mig_gap" => {
                    return format!(
                        "{name}: {} blocked after {from_core}→{to_core} at {}",
                        fmt(y),
                        fmt(x)
                    );
                }
                "pair_rate" => {
                    return format!(
                        "{from_core}→{to_core}: {} since previous pair migration at {}",
                        fmt(y),
                        fmt(x)
                    );
                }
                "pair_gap" => {
                    let bounce = if t.is_lock_bounce(merge_key, *ns) {
                        " · bounce"
                    } else {
                        ""
                    };
                    return format!(
                        "{from_core}→{to_core}: {} blocked after migration at {}{bounce}",
                        fmt(y),
                        fmt(x)
                    );
                }
                _ => {}
            }
        }
        _ => {}
    }
    let or = |s: &str, other: &str| if s.is_empty() { other.to_string() } else { s.to_string() };
    let name = || if mk.is_empty() { "?".to_string() } else { task_name(t, mk) };
    match kind {
        "response" => format!("{}: {} ready→complete at {}", name(), fmt(y), fmt(x)),
        "ready_gap" => format!("{}: ready gap {} at {}", name(), fmt(y), fmt(x)),
        "activation" => format!("{}: activation error {} at {}", name(), fmt(y), fmt(x)),
        "mutex_wait" => {
            let object = match &p.payload {
                Payload::Wait { object } => object.as_str(),
                _ => "",
            };
            format!("{} ← {}: wait {} at {}", name(), or(object, "?"), fmt(y), fmt(x))
        }
        "sync_hold" => format!("{}: hold {} at {}", or(mk, "?"), fmt(y), fmt(x)),
        "idle" => format!("{}: idle {} at {}", or(mk, "core"), fmt(y), fmt(x)),
        "tick" => format!("Tick interval {} at {}", fmt(y), fmt(x)),
        "switch_overhead" => {
            let core = if mk.is_empty() { "core" } else { mk };
            format!("{core}: switch overhead {} at {}", fmt(y), fmt(x))
        }
        "irq_latency" => {
            let label = match misc::parse_irq_latency_plot_key(mk) {
                Some((core, irq)) => format!("{core} IRQ {irq}"),
                None if !mk.is_empty() => mk.to_string(),
                None => "interrupt".into(),
            };
            format!("{label}: interrupt latency {} at marker {}", fmt(y), fmt(x))
        }
        "concurrency" => format!("{mk} active cores: dwell {} starting {}", fmt(y), fmt(x)),
        _ => format!("{} at {}", fmt(y), fmt(x)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same as in BTFViewer/tests/test_metric_validity.py.
    #[test]
    fn marks_from_charts_say_what_they_mark() {
        let text = "#timeScale ns\n0,Core_0,0,T,[0/7]Worker,0,resume,\n10,Core_0,0,T,[0/7]Worker,0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let mk = t.task_repr.keys().next().unwrap().to_string();
        let name = task_name(&t, &mk);
        let note = |kind, key: &str, payload| point_note(&t, kind, key, None, &PlotPoint { x: 300, y: 14.0, payload, color: None });
        let dict = || Payload::Other { class: "dict", ends: None };
        let at = "at 300.000 ns";
        assert_eq!(note("response", &mk, dict()), format!("{name}: 14.000 ns ready→complete {at}"));
        assert_eq!(note("ready_gap", &mk, Payload::None), format!("{name}: ready gap 14.000 ns {at}"));
        assert_eq!(note("activation", &mk, Payload::None), format!("{name}: activation error 14.000 ns {at}"));
        let wait = Payload::Wait { object: "mutex:0x10".into() };
        assert_eq!(note("mutex_wait", &mk, wait), format!("{name} ← mutex:0x10: wait 14.000 ns {at}"));
        assert_eq!(note("sync_hold", "mutex:0x10", dict()), format!("mutex:0x10: hold 14.000 ns {at}"));
        assert_eq!(note("idle", "Core_0", Payload::None), format!("Core_0: idle 14.000 ns {at}"));
    }
}
