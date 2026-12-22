//! Non-task plot points (`_build_plot_points` for tick, interval, tag,
//! tag_interval, priority, switch_overhead, irq_latency, concurrency, idle,
//! sync_hold, mutex_wait) and the tag value helpers.
//!
//! Python sources: `stats._StatsPanel._build_plot_points` and the
//! `parser.py` builders `_interval_plot_points`, `_tag_plot_points`,
//! `_tag_interval_plot_points`, `_priority_plot_points`,
//! `_switch_overhead_plot_points`, `interrupt_latency_plot_points`,
//! `_concurrency_level_plot_points`, `_idle_fragment_plot_points`,
//! `_sync_hold_plot_points`, `_mutex_wait_plot_points`; tag helpers
//! `_tag_preferences`, `_tag_chart_preferences`, `_tag_transform`,
//! `_tag_inverse`, `_tag_axis_bounds`, `_tag_channel_label`,
//! `_format_tag_value`, `_interpret_tag_value`.

use super::{Payload, PlotColor, PlotData, PlotPoint, PlotRequest};
use crate::model::{BtfTrace, TagSample};
use crate::names::{is_idle_task_name, parse_task_name, task_display_name, STI_EXPANDABLE_RE};
use crate::stats::StatsCtx;
use indexmap::IndexMap;

/// `QColor("#64B5F6")`: tick, concurrency and sync-hold plots.
const BLUE: u32 = 0x64B5F6;
/// Priority plot colour and non-inversion episodes.
const ORANGE: u32 = 0xF39C12;
/// Priority inversion suspects.
const RED: u32 = 0xE74C3C;

/// `_build_plot_points` for the kinds listed in the module doc.
pub fn build(cx: &StatsCtx, req: &PlotRequest) -> Option<PlotData> {
    let t = cx.t;
    let (lo, hi) = (cx.lo, cx.hi);
    let mk = req.mk.as_str();
    let data = |title: String, points: Vec<PlotPoint>, color: PlotColor| PlotData {
        kind: req.kind.clone(),
        mk: req.mk.clone(),
        title,
        color,
        points,
        preemptor: None,
    };
    match req.kind.as_str() {
        "tick" => {
            let times: Vec<i64> = match (lo, hi) {
                (Some(lo), Some(hi)) => t
                    .tick_sti_times
                    .iter()
                    .copied()
                    .filter(|&x| lo <= x && x <= hi)
                    .collect(),
                _ => t.tick_sti_times.clone(),
            };
            if times.len() < 2 {
                return None;
            }
            let pts = times
                .windows(2)
                .map(|w| point(w[1], (w[1] - w[0]) as f64, Payload::None))
                .collect();
            Some(data(
                "Tick Interval Distribution".into(),
                pts,
                PlotColor::Hex(BLUE),
            ))
        }
        "interval" => {
            // `self._plot_interval_id or mk`
            let iid = req
                .interval_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(mk);
            let pts = interval_plot_points(t, iid, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("Interval {iid} — Duration"),
                pts,
                PlotColor::Interval(iid.to_string()),
            ))
        }
        "tag" | "tag_interval" => {
            let (pts, what) = if req.kind == "tag_interval" {
                (tag_interval_plot_points(t, mk, lo, hi), "Interval")
            } else {
                (tag_plot_points(t, mk, lo, hi), "Value")
            };
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{} — {what}", tag_channel_label(mk, t)),
                pts,
                PlotColor::Tag(mk.to_string()),
            ))
        }
        "priority" => {
            let eps: Vec<_> = t
                .priority_episodes_by_mk
                .get(mk)
                .map(Vec::as_slice)
                .unwrap_or(&[])
                .iter()
                .filter(|ep| {
                    !ep.truncated && priority_overlaps_range(ep.start_ns, ep.stop_ns, lo, hi)
                })
                .collect();
            let first = eps.first()?;
            let name = task_display_name(t.task_repr.get(mk).map(String::as_str).unwrap_or(mk));
            let base = t
                .task_base_priority
                .get(mk)
                .copied()
                .unwrap_or(first.base_pri);
            let peak = eps
                .iter()
                .map(|ep| ep.peak_pri)
                .max()
                .unwrap_or(first.peak_pri);
            let pts = eps
                .iter()
                .map(|ep| PlotPoint {
                    x: ep.stop_ns,
                    y: (ep.stop_ns - ep.start_ns) as f64,
                    payload: Payload::Priority((*ep).clone()),
                    color: Some(if ep.inversion_suspect { RED } else { ORANGE }),
                })
                .collect();
            Some(data(
                format!("{name} — Priority Boost (base {base}→peak {peak})"),
                pts,
                PlotColor::Hex(ORANGE),
            ))
        }
        "switch_overhead" => {
            let pts = switch_overhead_plot_points(t, mk, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{mk} — Kernel Switch Overhead"),
                pts,
                PlotColor::Core(mk.to_string()),
            ))
        }
        "irq_latency" => {
            let (core, irq) = parse_irq_latency_plot_key(mk)?;
            let pts = interrupt_latency_plot_points(t, &core, irq, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{core} IRQ {irq} — Interrupt Latency"),
                pts,
                PlotColor::Core(core),
            ))
        }
        "concurrency" => {
            let (n_active, text) = py_int(mk)?;
            let pts = concurrency_level_plot_points(t, n_active, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{text} Active Cores — Interval Duration"),
                pts,
                PlotColor::Hex(BLUE),
            ))
        }
        "idle" => {
            let pts = idle_fragment_plot_points(t, mk, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{mk} — Idle Fragment Duration"),
                pts,
                PlotColor::Core(mk.to_string()),
            ))
        }
        "sync_hold" => {
            let pts = sync_hold_plot_points(t, mk, lo, hi);
            if pts.is_empty() {
                return None;
            }
            Some(data(
                format!("{mk} — Hold Duration"),
                pts,
                PlotColor::Hex(BLUE),
            ))
        }
        "mutex_wait" => {
            let obj = req.mutex_object.as_deref().unwrap_or("");
            let pts = mutex_wait_plot_points(t, mk, obj, lo, hi);
            if pts.is_empty() {
                return None;
            }
            let raw = t.task_repr.get(mk).map(String::as_str).unwrap_or(mk);
            let name = task_display_name(raw);
            Some(data(
                format!("{name} ← {obj} — Mutex Wait Duration"),
                pts,
                PlotColor::Task(raw.to_string()),
            ))
        }
        _ => None,
    }
}

fn point(x: i64, y: f64, payload: Payload) -> PlotPoint {
    PlotPoint {
        x,
        y,
        payload,
        color: None,
    }
}

// ---------------------------------------------------------------------------
// Builders (parser.py)
// ---------------------------------------------------------------------------

/// `_interval_plot_points`: `(stop_ns, duration, inst)` per overlapping instance.
fn interval_plot_points(
    t: &BtfTrace,
    iid: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let insts = t
        .interval_instances_by_id
        .get(iid)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    insts
        .iter()
        // `_interval_overlaps_range`
        .filter(|i| match (lo, hi) {
            (Some(lo), Some(hi)) => i.stop_ns >= lo && i.start_ns <= hi,
            _ => true,
        })
        .map(|i| {
            point(
                i.stop_ns,
                (i.stop_ns - i.start_ns) as f64,
                Payload::Interval {
                    id: i.id.clone(),
                    start_ns: i.start_ns,
                    stop_ns: i.stop_ns,
                    start_core: i.start_core.clone(),
                    stop_core: i.stop_core.clone(),
                },
            )
        })
        .collect()
}

/// `_tag_overlaps_range`.
fn tag_in_range(s: &TagSample, lo: Option<i64>, hi: Option<i64>) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => lo <= s.time_ns && s.time_ns <= hi,
        _ => true,
    }
}

fn tag_payload(s: &TagSample) -> Payload {
    Payload::Tag {
        channel: s.channel.clone(),
        time_ns: s.time_ns,
        core: s.core.clone(),
    }
}

fn tag_samples<'a>(t: &'a BtfTrace, ch: &str) -> &'a [TagSample] {
    t.tag_samples_by_channel
        .get(ch)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// `_tag_plot_points`: `(time_ns, value, sample)` in the channel's representation.
fn tag_plot_points(t: &BtfTrace, ch: &str, lo: Option<i64>, hi: Option<i64>) -> Vec<PlotPoint> {
    let prefs = tag_chart_preferences(t, ch);
    tag_samples(t, ch)
        .iter()
        .filter(|s| tag_in_range(s, lo, hi))
        .filter_map(|s| {
            Some(point(
                s.time_ns,
                tag_sample_value(s, &prefs.format)?,
                tag_payload(s),
            ))
        })
        .collect()
}

/// `_tag_interval_plot_points`: positive gaps between consecutive in-scope samples.
fn tag_interval_plot_points(
    t: &BtfTrace,
    ch: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let samples: Vec<&TagSample> = tag_samples(t, ch)
        .iter()
        .filter(|s| tag_in_range(s, lo, hi))
        .collect();
    samples
        .windows(2)
        .filter_map(|w| {
            let gap = w[1].time_ns - w[0].time_ns;
            (gap > 0).then(|| point(w[1].time_ns, gap as f64, tag_payload(w[1])))
        })
        .collect()
}

/// `_tag_sample_value(sample, representation)` = `_interpret_tag_value(
/// sample.raw_value or sample.raw_uint32, representation)`. Both inputs
/// reduce to the same 32-bit pattern (`_tag_raw_uint32` of the note), which
/// the parser already stored as `raw_uint32`.
pub fn tag_sample_value(s: &TagSample, format: &str) -> Option<f64> {
    interpret_tag_bits(s.raw_uint32, format)
}

/// `_interpret_tag_value` on an already-masked 32-bit pattern.
pub fn interpret_tag_bits(bits: u32, format: &str) -> Option<f64> {
    match tag_format(format) {
        "int32" => Some(bits as i32 as f64),
        "float32" => {
            let v = f32::from_bits(bits) as f64;
            v.is_finite().then_some(v)
        }
        _ => Some(bits as f64),
    }
}

/// `_priority_overlaps_range` (strict on both ends).
fn priority_overlaps_range(start: i64, stop: i64, lo: Option<i64>, hi: Option<i64>) -> bool {
    match (lo, hi) {
        (Some(lo), Some(hi)) => stop > lo && start < hi,
        _ => true,
    }
}

/// `_switch_overhead_plot_points`: `(switch_ns, max(gap, 0), None)` per
/// consecutive `core_segs` pair whose later start is in scope.
fn switch_overhead_plot_points(
    t: &BtfTrace,
    core: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let segs = t.core_segs.get(core).map(Vec::as_slice).unwrap_or(&[]);
    if segs.len() < 2 {
        return Vec::new();
    }
    segs.windows(2)
        .filter(|w| match (lo, hi) {
            (Some(lo), Some(hi)) => lo <= w[1].start && w[1].start <= hi,
            _ => true,
        })
        .map(|w| {
            point(
                w[1].start,
                (w[1].start - w[0].end).max(0) as f64,
                Payload::None,
            )
        })
        .collect()
}

/// `interrupt_latency_plot_points`: `(marker_time, latency in trace units,
/// marker_time)` for one core / IRQ, sorted by marker time (stable).
fn interrupt_latency_plot_points(
    t: &BtfTrace,
    core: &str,
    irq: i64,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    // `str(getattr(trace, "time_scale", "ns") or "ns")`
    let scale = if t.time_scale.is_empty() {
        "ns"
    } else {
        t.time_scale.as_str()
    };
    let mut pts: Vec<PlotPoint> = crate::stats::timing::irq_latency_samples(t, lo, hi)
        .into_iter()
        .filter(|s| s.core == core && i64::try_from(s.irq).is_ok_and(|v| v == irq))
        .map(|s| {
            point(
                s.time,
                crate::timefmt::from_ns(s.ns, scale),
                Payload::Other {
                    class: "int",
                    ends: None,
                },
            )
        })
        .collect();
    pts.sort_by_key(|p| p.x);
    pts
}

/// `_concurrency_level_plot_points`: `(interval_start, duration, None)` for
/// every stretch where exactly `active_cores` cores run a non-idle,
/// non-TICK segment.
fn concurrency_level_plot_points(
    t: &BtfTrace,
    active_cores: i128,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let t0 = lo.unwrap_or(t.time_min);
    let t1 = hi.unwrap_or(t.time_max);
    let n_cores = t.core_names.len() as i128;
    if n_cores <= 0 || t1 <= t0 {
        return Vec::new();
    }
    let target = active_cores.clamp(0, n_cores);
    let mut events: Vec<(i64, i64)> = Vec::new();
    for core in &t.core_names {
        for s in t.core_segs.get(core).map(Vec::as_slice).unwrap_or(&[]) {
            let tname = parse_task_name(&s.task).2;
            if is_idle_task_name(&tname) || tname == "TICK" {
                continue;
            }
            let (mut a, mut b) = (s.start, s.end);
            if b <= t0 || a >= t1 {
                continue;
            }
            a = a.max(t0);
            b = b.min(t1);
            if b <= a {
                continue;
            }
            events.push((a, 1));
            events.push((b, -1));
        }
    }
    events.sort_unstable();
    let mut pts = Vec::new();
    let mut active: i128 = 0;
    let mut prev_t = t0;
    for (tm, delta) in events {
        if tm > prev_t {
            if active.clamp(0, n_cores) == target {
                pts.push(point(prev_t, (tm - prev_t) as f64, Payload::None));
            }
            prev_t = tm;
        }
        active += delta as i128;
    }
    if t1 > prev_t && active.clamp(0, n_cores) == target {
        pts.push(point(prev_t, (t1 - prev_t) as f64, Payload::None));
    }
    pts
}

/// `_idle_fragment_plot_points`: `(idle_start, duration, None)` per IDLE
/// fragment on `core`, clipped to the scope.
fn idle_fragment_plot_points(
    t: &BtfTrace,
    core: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    let eff_lo = lo.unwrap_or(t.time_min);
    let eff_hi = hi.unwrap_or(t.time_max);
    let mut pts = Vec::new();
    for seg in t.core_segs.get(core).map(Vec::as_slice).unwrap_or(&[]) {
        let slo = seg.start.max(eff_lo);
        let shi = seg.end.min(eff_hi);
        if slo >= shi {
            continue;
        }
        if !is_idle_task_name(&parse_task_name(&seg.task).2) {
            continue;
        }
        pts.push(point(slo, (shi - slo) as f64, Payload::None));
    }
    pts
}

/// `_sync_hold_plot_points`: `(hold_start, duration, hold_dict)` for one
/// sync object. Hold dicts always carry `start_ns` / `stop_ns`, so a click
/// marks both ends.
fn sync_hold_plot_points(
    t: &BtfTrace,
    key: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    if !t.has_sync_object_instrumentation {
        return Vec::new();
    }
    let Some(obj) = t.sync_objects.get(key) else {
        return Vec::new();
    };
    obj.holds
        .iter()
        .filter(|h| h.stop_ns >= h.start_ns)
        .filter(|h| match (lo, hi) {
            (Some(lo), Some(hi)) => h.stop_ns >= lo && h.start_ns <= hi,
            _ => true,
        })
        .map(|h| {
            point(
                h.start_ns,
                (h.stop_ns - h.start_ns) as f64,
                Payload::Other {
                    class: "dict",
                    ends: Some((h.start_ns, h.stop_ns)),
                },
            )
        })
        .collect()
}

/// `_mutex_wait_plot_points(pair_mutex_waits(harvest_mutex_holds(trace, lo,
/// hi)), waiter_mk, obj_key)`. Wait dicts carry `start` / `stop` (not
/// `start_ns` / `stop_ns`), so they have no endpoints.
fn mutex_wait_plot_points(
    t: &BtfTrace,
    waiter_mk: &str,
    obj: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<PlotPoint> {
    use crate::stats::syncs::{harvest_mutex_holds, mutex_handoff_slack, pair_mutex_waits};
    if waiter_mk.is_empty() || obj.is_empty() {
        return Vec::new();
    }
    pair_mutex_waits(&harvest_mutex_holds(t, lo, hi), mutex_handoff_slack(t))
        .into_iter()
        .filter(|w| w.waiter_mk == waiter_mk && w.object == obj && w.duration > 0)
        .map(|w| {
            point(
                w.start,
                w.duration as f64,
                Payload::Other {
                    class: "dict",
                    ends: None,
                },
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// Python `str.isspace` for one character (Rust's `White_Space` plus the
/// ASCII information separators U+001C..U+001F that Python also strips).
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `int(text)` for base-10 strings: surrounding whitespace, an
/// optional sign, ASCII digits with single `_` separators. Returns the value
/// (saturated to `i128`) and its canonical decimal text (`str(int(text))`).
fn py_int(text: &str) -> Option<(i128, String)> {
    let s = text.trim_matches(py_space);
    let (neg, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
        return None;
    }
    let mut digits = String::with_capacity(body.len());
    for c in body.chars() {
        match c {
            '0'..='9' => digits.push(c),
            '_' => {}
            _ => return None,
        }
    }
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some((0, "0".into()));
    }
    let mag: i128 = digits.parse().unwrap_or(i128::MAX);
    let text = if neg {
        format!("-{digits}")
    } else {
        digits.to_string()
    };
    Some((if neg { -mag } else { mag }, text))
}

/// `parse_irq_latency_plot_key`: `"core|irq"` → `(core, irq)`. An IRQ number
/// outside `i64` (which no sample can carry) is reported as `None`.
pub fn parse_irq_latency_plot_key(key: &str) -> Option<(String, i64)> {
    let (core, irq_text) = key.rsplit_once('|')?;
    let (irq, _) = py_int(irq_text)?;
    let irq = i64::try_from(irq).ok()?;
    if core.is_empty() {
        return None;
    }
    Some((core.to_string(), irq))
}

// ---------------------------------------------------------------------------
// Tag helpers
// ---------------------------------------------------------------------------

/// `_TAG_REPRESENTATIONS`.
pub const TAG_REPRESENTATIONS: &[&str] = &["uint32", "int32", "float32"];

/// `2.0 ** -149`: smallest positive subnormal float32 (`_FLOAT32_LOG_FLOOR`).
const FLOAT32_LOG_FLOOR: f64 = f64::from_bits(874u64 << 52);

fn tag_format(format: &str) -> &str {
    if TAG_REPRESENTATIONS.contains(&format) {
        format
    } else {
        "uint32"
    }
}

/// Tag chart preferences (`_tag_chart_preferences` → `_tag_preferences`).
#[derive(Clone, Debug, PartialEq)]
pub struct TagPrefs {
    /// `"linear"` or `"log2"`.
    pub scale: String,
    /// `"uint32"`, `"int32"`, `"float32"`, … (`_tag_preferences()["format"]`).
    pub format: String,
    pub include_zero: bool,
    /// User alias for the channel (`"alias"` key; empty = none).
    pub alias: String,
}

impl Default for TagPrefs {
    /// `_tag_preferences()`: UInt32 / Linear / fit range, no alias.
    fn default() -> Self {
        TagPrefs {
            scale: "linear".into(),
            format: "uint32".into(),
            include_zero: false,
            alias: String::new(),
        }
    }
}

/// `_normalize_tag_alias`: tabs / line breaks → spaces, stripped, ≤ 80 chars.
pub fn normalize_tag_alias(value: &str) -> String {
    let s: String = value
        .chars()
        .map(|c| {
            if matches!(c, '\r' | '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    s.trim_matches(py_space).chars().take(80).collect()
}

/// `_tag_preferences(value)` for a stored `trace.tag_representations[channel]`
/// value: a legacy representation string (`"uint32"`, `"log2-uint32"`, …) or
/// a `{format, scale, includeZero, alias}` object; anything else (`None`)
/// gives the defaults.
pub fn tag_preferences(value: Option<&serde_json::Value>) -> TagPrefs {
    use serde_json::Value;
    match value {
        Some(Value::String(s)) => TagPrefs {
            format: tag_format(s).to_string(),
            scale: if s == "log2-uint32" { "log2" } else { "linear" }.into(),
            include_zero: false,
            alias: String::new(),
        },
        Some(Value::Object(m)) => {
            let format = m
                .get("format")
                .and_then(Value::as_str)
                .map(tag_format)
                .unwrap_or("uint32");
            let scale = if m.get("scale").and_then(Value::as_str) == Some("log2") {
                "log2"
            } else {
                "linear"
            };
            let alias = m
                .get("alias")
                .and_then(Value::as_str)
                .map(normalize_tag_alias)
                .unwrap_or_default();
            TagPrefs {
                format: format.to_string(),
                scale: scale.into(),
                include_zero: m.get("includeZero") == Some(&Value::Bool(true)),
                alias,
            }
        }
        _ => TagPrefs::default(),
    }
}

/// `_tag_chart_preferences(trace, channel)`.
pub fn tag_chart_preferences(t: &BtfTrace, channel: &str) -> TagPrefs {
    settings(t).get(channel).cloned().unwrap_or_default()
}

fn settings(t: &BtfTrace) -> std::sync::RwLockReadGuard<'_, IndexMap<String, TagPrefs>> {
    t.tag_representations.read().unwrap_or_else(|e| e.into_inner())
}

/// The user changed something for this channel.
pub fn has_tag_settings(t: &BtfTrace, channel: &str) -> bool {
    settings(t).contains_key(channel)
}

/// `_TAG_REPRESENTATION_LABELS[format]`
pub fn tag_format_label(format: &str) -> &'static str {
    match tag_format(format) {
        "int32" => "Int32",
        "float32" => "Float32",
        _ => "UInt32",
    }
}

/// A choice in the menu of a tag channel.
#[derive(Clone, Debug, PartialEq)]
pub enum TagCommand {
    /// One of [`TAG_REPRESENTATIONS`].
    Format(&'static str),
    Log2(bool),
    ToggleZero,
    /// Empty: back to the channel's own name.
    Alias(String),
    /// These settings for every tag channel; each keeps its name.
    All,
    /// Back to the defaults, but with the same name.
    Reset,
}

/// `_update_tag_preferences(trace, channel, command)`
pub fn update_tag_preferences(t: &BtfTrace, channel: &str, command: &TagCommand) {
    let mut p = tag_chart_preferences(t, channel);
    let mut all = t.tag_representations.write().unwrap_or_else(|e| e.into_inner());
    match command {
        TagCommand::Format(f) => p.format = tag_format(f).into(),
        TagCommand::Log2(on) => p.scale = if *on { "log2" } else { "linear" }.into(),
        TagCommand::ToggleZero => p.include_zero = !p.include_zero,
        TagCommand::Alias(name) => p.alias = normalize_tag_alias(name),
        TagCommand::Reset if p.alias.is_empty() => {
            all.shift_remove(channel);
            return;
        }
        TagCommand::Reset => p = TagPrefs { alias: p.alias, ..Default::default() },
        TagCommand::All => {
            for ch in &t.tag_channels {
                let alias = all.get(ch).map(|q| q.alias.clone()).unwrap_or_default();
                all.insert(ch.clone(), TagPrefs { alias, ..p.clone() });
            }
            return;
        }
    }
    all.insert(channel.to_string(), p);
}

/// `json.dumps(trace.tag_representations)`, for the settings file.
pub fn tag_settings_json(t: &BtfTrace) -> String {
    let all: serde_json::Map<String, serde_json::Value> = settings(t)
        .iter()
        .map(|(ch, p)| {
            let mut o = serde_json::json!({"format": p.format, "scale": p.scale, "includeZero": p.include_zero});
            if !p.alias.is_empty() {
                o["alias"] = p.alias.as_str().into();
            }
            (ch.clone(), o)
        })
        .collect();
    crate::ai::pyjson::dumps(&serde_json::Value::Object(all), crate::ai::pyjson::Opts::DEFAULT)
}

/// The saved settings of the channels the trace has (`_load_tab_view_state`).
pub fn load_tag_settings(t: &BtfTrace, json: &str) {
    use serde_json::Value;
    let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(json) else { return };
    let known = |v: &Value| v.is_object() || v.as_str().is_some_and(|s| TAG_REPRESENTATIONS.contains(&s) || s == "log2-uint32");
    let all = saved.iter().filter(|(ch, v)| t.tag_channels.contains(ch) && known(v)).map(|(ch, v)| (ch.clone(), tag_preferences(Some(v)))).collect();
    *t.tag_representations.write().unwrap_or_else(|e| e.into_inner()) = all;
}

/// `_tag_preferences(prefs)` re-normalisation applied by the transforms.
fn norm(p: &TagPrefs) -> (bool, bool) {
    (p.scale == "log2", tag_format(&p.format) == "float32")
}

/// Python `math.copysign(x, sign)`.
fn copysign(x: f64, sign: f64) -> f64 {
    x.copysign(sign)
}

/// `_tag_transform(value, prefs)`.
pub fn tag_transform(v: f64, p: &TagPrefs) -> f64 {
    let (log2, float32) = norm(p);
    if !log2 {
        return v;
    }
    if float32 {
        if v == 0.0 {
            return 0.0;
        }
        return copysign((1.0 + v.abs() / FLOAT32_LOG_FLOOR).log2(), v);
    }
    copysign(v.abs().ln_1p() / std::f64::consts::LN_2, v)
}

/// `_tag_inverse(value, prefs)`.
pub fn tag_inverse(v: f64, p: &TagPrefs) -> f64 {
    let (log2, float32) = norm(p);
    if !log2 {
        return v;
    }
    if float32 {
        if v == 0.0 {
            return 0.0;
        }
        // Python `2.0 ** x` is libm `pow(2.0, x)`; `black_box` keeps LLVM
        // from rewriting a constant-base pow into `exp2`, which differs from
        // `pow` in the last ulp on some libms.
        let two = std::hint::black_box(2.0f64);
        return copysign(FLOAT32_LOG_FLOOR * (two.powf(v.abs()) - 1.0), v);
    }
    copysign((v.abs() * std::f64::consts::LN_2).exp_m1(), v)
}

/// `_tag_axis_bounds(values, prefs)`: finite min / max, optionally anchored
/// at zero, padded by 5 % (or ±0.5) when flat; `(0, 1)` when empty.
pub fn tag_axis_bounds(values: &[f64], p: &TagPrefs) -> (f64, f64) {
    let mut it = values.iter().copied().filter(|v| v.is_finite());
    let Some(first) = it.next() else {
        return (0.0, 1.0);
    };
    // Python min()/max(): keep the first extreme on ties.
    let (mut lo, mut hi) = (first, first);
    for v in it {
        if v < lo {
            lo = v;
        }
        if v > hi {
            hi = v;
        }
    }
    if p.include_zero {
        // min(0, lo) / max(0, hi): 0 unless lo < 0 / hi > 0.
        lo = if lo < 0.0 { lo } else { 0.0 };
        hi = if hi > 0.0 { hi } else { 0.0 };
    }
    if lo == hi {
        let pad = lo.abs() * 0.05;
        let pad = if pad == 0.0 { 0.5 } else { pad };
        return (lo - pad, hi + pad);
    }
    (lo, hi)
}

/// `_tag_channel_label(channel, trace)`: the user alias, else `Tag N` /
/// `Tag` for `tagN_event` / `tag_event` channels, else the channel name.
pub fn tag_channel_label(channel: &str, t: &BtfTrace) -> String {
    let alias = tag_chart_preferences(t, channel).alias;
    if alias.is_empty() { tag_plain_label(channel) } else { alias }
}

/// The user's name for a channel, else the channel's own (timeline rows).
pub fn tag_alias_or(channel: &str, t: &BtfTrace) -> String {
    let alias = tag_chart_preferences(t, channel).alias;
    if alias.is_empty() { channel.to_string() } else { alias }
}

/// `_tag_channel_label(channel)`: without the user's name.
pub fn tag_plain_label(channel: &str) -> String {
    // Python `$` also matches before one trailing newline.
    let probe = channel.strip_suffix('\n').unwrap_or(channel);
    match STI_EXPANDABLE_RE.captures(probe) {
        Some(c) => match c.get(1) {
            Some(d) => format!("Tag {}", d.as_str()),
            None => "Tag".into(),
        },
        None => channel.to_string(),
    }
}

/// `_format_tag_value`: integral values as `f"{int(v):,}"`, others `f"{v:g}"`.
pub fn format_tag_value(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 {
        let neg = v < 0.0;
        let digits = if v.abs() < 1e38 {
            (v.abs() as u128).to_string()
        } else {
            big_int_digits(v.abs())
        };
        let grouped = group_thousands(&digits);
        return if neg { format!("-{grouped}") } else { grouped };
    }
    py_g(v)
}

fn group_thousands(digits: &str) -> String {
    let n = digits.len();
    let mut out = String::with_capacity(n + n / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Exact decimal digits of a large integral, positive `f64`.
fn big_int_digits(v: f64) -> String {
    let bits = v.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i64 - 1075;
    let mant = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    // Little-endian base-1e9 limbs.
    const BASE: u64 = 1_000_000_000;
    let mut limbs: Vec<u64> = vec![mant % BASE, (mant / BASE) % BASE, mant / BASE / BASE];
    let mut shift = exp.max(0);
    while shift > 0 {
        let k = shift.min(29);
        let mut carry = 0u64;
        for l in limbs.iter_mut() {
            let x = (*l << k) + carry;
            *l = x % BASE;
            carry = x / BASE;
        }
        while carry > 0 {
            limbs.push(carry % BASE);
            carry /= BASE;
        }
        shift -= k;
    }
    while limbs.len() > 1 && *limbs.last().unwrap() == 0 {
        limbs.pop();
    }
    let mut s = limbs.last().unwrap().to_string();
    for l in limbs.iter().rev().skip(1) {
        s.push_str(&format!("{l:09}"));
    }
    s
}

/// Python `f"{v:g}"` (6 significant digits, trailing zeros stripped).
/// Private copy of `stats::syncs::py_g`.
fn py_g(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let e = format!("{v:.5e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        strip(&format!("{:.*}", (5 - exp) as usize, v))
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", strip(mant), sign, exp.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_value_text() {
        assert_eq!(format_tag_value(8320.0), "8,320");
        assert_eq!(format_tag_value(-1234567.0), "-1,234,567");
        assert_eq!(format_tag_value(-0.0), "0");
        assert_eq!(format_tag_value(0.5), "0.5");
        assert_eq!(
            format_tag_value(1e300),
            group_thousands(&big_int_digits(1e300))
        );
        assert!(big_int_digits(1e300).starts_with("10000000000000000525047602552044202487"));
        assert_eq!(big_int_digits(2f64.powi(70)), "1180591620717411303424");
        assert_eq!(format_tag_value(f64::INFINITY), "inf");
        assert_eq!(format_tag_value(f64::NAN), "nan");
    }

    #[test]
    fn keys() {
        assert_eq!(
            parse_irq_latency_plot_key("Core_0|5"),
            Some(("Core_0".into(), 5))
        );
        assert_eq!(
            parse_irq_latency_plot_key("a|b|+1_0 "),
            Some(("a|b".into(), 10))
        );
        assert_eq!(parse_irq_latency_plot_key("|5"), None);
        assert_eq!(parse_irq_latency_plot_key("Core_0|"), None);
        assert_eq!(parse_irq_latency_plot_key("Core_0|1__0"), None);
        assert_eq!(py_int(" -007 "), Some((-7, "-7".into())));
        assert_eq!(py_int("-0"), Some((0, "0".into())));
        assert_eq!(py_int("3.0"), None);
    }

    /// As Python prints them for the same steps.
    #[test]
    fn tag_settings_change_and_come_back() {
        use TagCommand::*;
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let t = BtfTrace { tag_channels: names(&["tag0_event", "tag1_event"]), ..Default::default() };
        let mut seen = vec![];
        for (ch, c) in [
            ("tag1_event", Format("float32")),
            ("tag1_event", Log2(true)),
            ("tag1_event", Alias(" Motor\tspeed ".into())),
            ("tag0_event", Alias("µ \"x\"".into())),
            ("tag1_event", ToggleZero),
            ("tag1_event", All),
            ("tag1_event", Reset),
            ("tag1_event", Alias(" ".into())),
            ("tag1_event", Reset),
        ] {
            update_tag_preferences(&t, ch, &c);
            seen.push(tag_settings_json(&t));
        }
        assert_eq!(seen[2], r#"{"tag1_event": {"format": "float32", "scale": "log2", "includeZero": false, "alias": "Motor speed"}}"#);
        assert_eq!(seen[5], r#"{"tag1_event": {"format": "float32", "scale": "log2", "includeZero": true, "alias": "Motor speed"}, "tag0_event": {"format": "float32", "scale": "log2", "includeZero": true, "alias": "\u00b5 \"x\""}}"#);
        assert!(seen[6].starts_with(r#"{"tag1_event": {"format": "uint32", "scale": "linear", "includeZero": false, "alias": "Motor speed"}, "#));
        assert!(seen[7].starts_with(r#"{"tag1_event": {"format": "uint32", "scale": "linear", "includeZero": false}, "#));
        assert!(seen[8].starts_with(r#"{"tag0_event""#));
        assert_eq!((tag_channel_label("tag0_event", &t), tag_alias_or("tag1_event", &t)), ("µ \"x\"".into(), "tag1_event".into()));

        let u = BtfTrace { tag_channels: names(&["tag0_event"]), ..Default::default() };
        load_tag_settings(&u, &seen[5]);
        assert_eq!(tag_settings_json(&u), seen[5].replacen(r#""tag1_event": {"format": "float32", "scale": "log2", "includeZero": true, "alias": "Motor speed"}, "#, "", 1), "only the trace's own channels");
        load_tag_settings(&u, "{not json");
        assert!(has_tag_settings(&u, "tag0_event"), "a damaged entry changes nothing");
        load_tag_settings(&u, r#"{"tag0_event": "log2-uint32"}"#);
        assert_eq!(tag_chart_preferences(&u, "tag0_event").scale, "log2");
        load_tag_settings(&u, r#"{"tag0_event": "hex"}"#);
        assert!(!has_tag_settings(&u, "tag0_event"));
    }

    #[test]
    fn prefs() {
        let d = tag_preferences(None);
        assert_eq!(d, TagPrefs::default());
        let j: serde_json::Value = serde_json::json!("log2-uint32");
        let p = tag_preferences(Some(&j));
        assert_eq!((p.format.as_str(), p.scale.as_str()), ("uint32", "log2"));
        let j = serde_json::json!({"format": "float32", "scale": "log2", "includeZero": 1, "alias": " a\tb "});
        let p = tag_preferences(Some(&j));
        assert_eq!(
            (
                p.format.as_str(),
                p.scale.as_str(),
                p.include_zero,
                p.alias.as_str()
            ),
            ("float32", "log2", false, "a b")
        );
        assert_eq!(tag_axis_bounds(&[], &d), (0.0, 1.0));
        assert_eq!(tag_axis_bounds(&[0.0, 0.0], &d), (-0.5, 0.5));
        assert_eq!(tag_axis_bounds(&[10.0, 10.0], &d), (9.5, 10.5));
    }
}
