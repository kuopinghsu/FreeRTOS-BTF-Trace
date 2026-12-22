//! The guided demo in the window: `MainWindow._demo_*`, the overlays of
//! `demo_inapp.py` and the opt-in localhost API of `demo_api.py`.
//!
//! The player runs on its own thread (`btf_core::demo::runner`) and sends
//! [`Msg`]s; the window answers one action per frame, so that every action
//! sees what the one before it has drawn.
use crate::app::{BtfApp, RightTab};
use crate::doc::{Reveal, RevealHow, SegKey};
use crate::notebook_dialog::{adv, reg};
use btf_core::names::time_from;
use btf_core::ai::pyjson::{dumps, py_str, Opts};
use btf_core::ai::exec_trace;
use btf_core::compare::pyfmt::{str_repr, strip};
use btf_core::demo::audio::{Audio, SystemAudio};
use btf_core::demo::runner::{Control, Host, Outcome, Runner};
use btf_core::demo;
use btf_core::names::task_merge_key;
use egui::{Align, Color32, Event, Id, Key, LayerId, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FG: Color32 = Color32::from_rgb(0xcd, 0xef, 0xff);
const BG: Color32 = Color32::from_rgb(0x1b, 0x3a, 0x4a);
const COMBO_BG: Color32 = Color32::from_rgb(0x16, 0x30, 0x3c);
const LINE: Color32 = Color32::from_rgb(0x2a, 0x5a, 0x70);
/// `_DEMO_MESSAGE_FADE_MS`
const FADE: f64 = 0.25;
/// `_ai_zoom_to_range` animation.
const ZOOM: f64 = 0.28;
/// How long `_demo_stats_section` keeps the section in place.
const SECTION: f64 = 0.28;
/// The buttons work this long after the start.
const ARM: f64 = 0.8;

type Answer = Result<Value, String>;

enum Req {
    Api(Value, Sender<Answer>),
    Target(String, Sender<Result<(i64, i64), String>>),
    Window(Sender<(f64, f64)>),
    Move(Pos2, f64, Sender<()>),
    Click(Pos2, Sender<()>),
    Toast(String, bool),
    Escape(Sender<()>),
}

struct Msg {
    /// The demo it belongs to; 0 = the localhost API.
    run: u64,
    req: Req,
}

/// The player's end of the channel.
struct Link {
    tx: Sender<Msg>,
    run: u64,
    ctx: egui::Context,
}

impl Link {
    fn send(&self, req: Req) {
        if self.tx.send(Msg { run: self.run, req }).is_ok() {
            self.ctx.request_repaint();
        }
    }

    /// None when the window dropped the question (the demo was stopped).
    fn ask<T>(&self, req: impl FnOnce(Sender<T>) -> Req) -> Option<T> {
        let (tx, rx) = channel();
        self.send(req(tx));
        rx.recv().ok()
    }
}

impl Host for Link {
    fn api(&mut self, payload: Value) -> Answer {
        self.ask(|tx| Req::Api(payload, tx)).unwrap_or_else(|| Err("the demo was stopped".into()))
    }

    fn target(&mut self, name: &str) -> Result<(i64, i64), String> {
        self.ask(|tx| Req::Target(name.to_string(), tx)).unwrap_or_else(|| Err("the demo was stopped".into()))
    }

    fn window(&mut self) -> (f64, f64) {
        self.ask(Req::Window).unwrap_or((1.0, 1.0))
    }

    fn move_pointer(&mut self, x: i64, y: i64, seconds: f64, go_on: &mut dyn FnMut() -> bool) {
        let (tx, rx) = channel();
        self.send(Req::Move(Pos2::new(x as f32, y as f32), seconds, tx));
        while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_millis(50)) {
            if !go_on() {
                return;
            }
        }
    }

    fn click(&mut self, x: i64, y: i64) {
        self.ask(|tx| Req::Click(Pos2::new(x as f32, y as f32), tx));
    }

    fn toast(&mut self, text: &str, error: bool) {
        self.send(Req::Toast(text.to_string(), error));
    }

    fn press_escape(&mut self) {
        self.ask(Req::Escape);
    }
}

// ---------------------------------------------------------------- state

struct Pending {
    xml: String,
    ai_case: Option<Value>,
    /// The demo starts when this trace is on screen.
    trace: String,
}

struct Running {
    id: u64,
    ctl: Arc<Control>,
    thread: Option<std::thread::JoinHandle<()>>,
    started: Instant,
    esc_at: Option<Instant>,
    skip_at: Option<Instant>,
}

/// `DemoPointerOverlay`
#[derive(Default)]
struct Pointer {
    at: Option<Pos2>,
    glide: Option<Glide>,
}

struct Glide {
    from: Pos2,
    to: Pos2,
    t0: Instant,
    seconds: f64,
    done: Sender<()>,
}

/// `DemoMessageOverlay`
#[derive(Default)]
struct Caption {
    text: String,
    opacity: f32,
    /// From, to, start, and whether it ends hidden.
    fade: Option<(f32, f32, Instant)>,
}

struct ZoomAnim {
    lo: i64,
    hi: i64,
    from: f64,
    t0: Instant,
}

enum Until {
    Fade,
    Zoom,
    Time(Instant),
}

pub struct DemoHost {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// Put back until a zoom has finished.
    next: Option<Msg>,
    waiting: Option<(Until, u64, Value, Sender<Answer>)>,
    pending: Option<Pending>,
    run: Option<Running>,
    runs: u64,
    pointer: Pointer,
    caption: Caption,
    zoom: Option<ZoomAnim>,
    /// Input frames of a simulated click.
    clicks: VecDeque<Vec<Event>>,
    hover: Option<Option<Pos2>>,
    /// Where the real mouse is.
    mouse: Option<Pos2>,
    /// `_central_host`, the area captions are centred in.
    host: Rect,
    banner: Rect,
    api_started: bool,
    /// 1.0 = real time; tests play without waiting.
    pub time_scale: f64,
    /// Where the player comes from; tests are silent.
    pub audio: fn() -> Box<dyn Audio>,
}

impl Default for DemoHost {
    fn default() -> Self {
        let (tx, rx) = channel();
        DemoHost {
            tx,
            rx,
            next: None,
            waiting: None,
            pending: None,
            run: None,
            runs: 0,
            pointer: Pointer::default(),
            caption: Caption::default(),
            zoom: None,
            clicks: VecDeque::new(),
            hover: None,
            mouse: None,
            host: Rect::NOTHING,
            banner: Rect::NOTHING,
            api_started: false,
            time_scale: 1.0,
            audio: || Box::<SystemAudio>::default(),
        }
    }
}

impl DemoHost {
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// The text of the demo bar while a demo runs.
    #[cfg(test)]
    pub fn status(&self) -> Option<String> {
        self.run.as_ref().map(|r| r.ctl.shown().status)
    }

    #[cfg(test)]
    pub fn paused(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.ctl.shown().paused)
    }

    #[cfg(test)]
    pub fn caption_text(&self) -> Option<&str> {
        Some(self.caption.text.as_str()).filter(|t| !t.is_empty())
    }

    #[cfg(test)]
    pub fn pointer_at(&self) -> Option<Pos2> {
        self.pointer.at
    }

    /// Anything of a demo is on screen or still to come.
    #[cfg(test)]
    pub fn visible(&self) -> bool {
        self.run.is_some() || self.pending.is_some() || self.pointer.at.is_some() || self.caption_text().is_some()
    }

    #[cfg(test)]
    pub fn ask_window(&self, p: Value) -> Receiver<Answer> {
        let (tx, rx) = channel();
        let _ = self.tx.send(Msg { run: 0, req: Req::Api(p, tx) });
        rx
    }

    #[cfg(test)]
    pub fn bar(&self) -> Rect {
        self.banner
    }

    /// The buttons and Space work.
    pub fn armed(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.started.elapsed().as_secs_f64() >= ARM * self.time_scale)
    }

    fn fade_to(&mut self, to: f32) {
        self.caption.fade = Some((self.caption.opacity, to, Instant::now()));
    }

    fn hide_pointer(&mut self) {
        if let Some(g) = self.pointer.glide.take() {
            let _ = g.done.send(());
        }
        self.pointer.at = None;
    }

    fn drop_caption(&mut self) {
        self.caption = Caption::default();
    }

    /// Moves what is moving; true while something is.
    fn advance(&mut self) -> bool {
        let scale = self.time_scale;
        let part = |t0: Instant, seconds: f64| {
            let s = seconds * scale;
            if s <= 0.0 { 1.0 } else { (t0.elapsed().as_secs_f64() / s).min(1.0) as f32 }
        };
        if let Some(g) = &self.pointer.glide {
            // The runner has already applied the time scale here.
            let t = if g.seconds <= 0.0 { 1.0 } else { (g.t0.elapsed().as_secs_f64() / g.seconds).min(1.0) as f32 };
            let p = (g.from + (g.to - g.from) * in_out_cubic(t)).round();
            self.hover = Some(Some(p));
            self.pointer.at = Some(p);
            if t >= 1.0 {
                let _ = g.done.send(());
                self.pointer.glide = None;
            }
        }
        if let Some((from, to, t0)) = self.caption.fade {
            let t = part(t0, FADE);
            self.caption.opacity = from + (to - from) * in_out_cubic(t);
            if t >= 1.0 {
                self.caption.fade = None;
                if to == 0.0 {
                    self.drop_caption();
                }
            }
        }
        self.pointer.glide.is_some() || self.caption.fade.is_some() || self.zoom.is_some() || self.waiting.is_some() || !self.clicks.is_empty() || self.hover.is_some()
    }
}

/// `QEasingCurve.InOutCubic`
fn in_out_cubic(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

// ---------------------------------------------------------------- widgets

type Marks = HashMap<&'static str, Rect>;

fn marks_key() -> Id {
    Id::unique("demo_marks")
}

/// Remembers where a widget is, for `<move target="…"/>`.
pub fn mark(ctx: &egui::Context, name: &'static str, r: Rect) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Marks>(marks_key()).insert(name, r);
    });
}

/// `_demo_target`: names a script may use → the widget's own name.
fn widget_of(target: &str) -> Option<&'static str> {
    Some(match target {
        "toolbar_task" => "tb:task",
        "toolbar_core" => "tb:core",
        "toolbar_load" => "tb:load",
        "toolbar_fit" => "tb:fit",
        "toolbar_1to1" => "tb:1to1",
        "toolbar_open" => "tb:open",
        "toolbar_horiz" => "tb:horiz",
        "toolbar_vert" => "tb:vert",
        "rail_heatmap" | "toolbar_heatmap" => "rail:heatmap",
        "rail_analysis" | "toolbar_analysis" => "rail:analysis",
        "rail_notebook" => "rail:notebook",
        "rail_compare" => "rail:compare",
        "rail_snapshot" => "rail:snapshot",
        "rail_help" => "rail:help",
        "rail_settings" | "toolbar_settings" => "rail:settings",
        "stats_tab" => "rail:stats",
        "marks_tab" => "rail:marks",
        "find_tab" => "rail:findr",
        "legend_tab" => "rail:legend",
        "ai_tab" => "rail:ai",
        "stats_summary" | "stats_panel" => "stats:summary",
        "stats_export_html" | "stats_export_csv" => "stats:export",
        "stats_health" => "stats:health",
        "stats_tick_dist" => "stats:tick_dist",
        "toolbar_limit" => "tb:limit",
        "stats_find" => "stats:find",
        _ => return None,
    })
}

/// Toolbar buttons a script can point at.
pub fn toolbar_name(name: &str) -> Option<&'static str> {
    widget_of(&format!("toolbar_{name}")).filter(|w| w.starts_with("tb:"))
}

/// Buttons of the two rails.
pub fn rail_name(name: &str) -> Option<&'static str> {
    match name {
        "findr" => Some("rail:findr"),
        _ => widget_of(&format!("rail_{name}")).or_else(|| widget_of(&format!("{name}_tab"))),
    }
}

impl BtfApp {
    /// What tools/demo_api_parity.py asks besides the demo's own actions.
    fn demo_test_op(&mut self, ctx: &egui::Context, op: &str, p: &Value) -> Result<Done, String> {
        match op {
            "_jump" => {
                let ns = p.get("ns").and_then(Value::as_i64).unwrap_or(0);
                if let Some(d) = self.doc_mut() {
                    d.jump_to(ns as f64);
                }
                self.record_evidence(ns, "", "Show on timeline");
            }
            "_shot" => crate::app::save_screenshot(ctx, p.get("path").and_then(Value::as_str).unwrap_or_default().into(), || ()),
            _ => {}
        }
        Ok(Done::Now(self.view_payload()))
    }
}

/// The middle of the widget drawn as `w`.
pub(crate) fn marked(ctx: &egui::Context, w: &str) -> Option<Pos2> {
    ctx.data(|d| d.get_temp::<Marks>(marks_key())).and_then(|m| m.get(w).map(|r| r.center()))
}

fn target_at(ctx: &egui::Context, name: &str) -> Result<Pos2, String> {
    let key = strip(name).to_lowercase();
    let w = widget_of(&key).ok_or_else(|| format!("unknown target {}", str_repr(name)))?;
    marked(ctx, w).ok_or_else(|| "demo target widget missing".into())
}

/// Called before a frame is drawn: a widget that is not drawn is not there.
fn clear_marks(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(marks_key(), Marks::new()));
}

// ---------------------------------------------------------------- payload

/// `str(payload.get(a) or payload.get(b) or "")`
fn text(p: &Value, keys: &[&str]) -> String {
    keys.iter().filter_map(|k| p.get(k)).find(|v| btf_core::ai::truthy(v)).map(py_str).unwrap_or_default()
}

/// `_demo_truthy`
fn on(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(v) => matches!(strip(&py_str(v)).to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
    }
}

/// `open=` / `close=` / `action=` of the window actions.
fn wants_open(p: &Value) -> bool {
    let action = strip(&text(p, &["action"])).to_lowercase();
    if p.get("open").is_some() {
        on(p.get("open"), true)
    } else if p.get("close").is_some() {
        !on(p.get("close"), true)
    } else {
        !matches!(action.as_str(), "close" | "hide" | "dismiss")
    }
}

/// `_parse_time_input`: nanoseconds.
fn parse_ns(s: &str) -> Option<f64> {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)^([+-]?\d+(?:\.\d*)?(?:e[+-]?\d+)?)\s*(ns?|us?|\u{b5}s?|ms?|s)?$").unwrap());
    let c = RE.captures(strip(s))?;
    let mult = match c.get(2).map_or("ns", |m| m.as_str()).to_lowercase().chars().next() {
        Some('u' | '\u{b5}') => 1e3,
        Some('m') => 1e6,
        Some('s') => 1e9,
        _ => 1.0,
    };
    Some((c[1].parse::<f64>().ok()? * mult).round_ties_even())
}

/// `_demo_parse_time_value`: a time in the trace's own unit.
fn time_value(raw: &Value, unit: &str, scale: &str) -> Result<i64, String> {
    let from = |ns: f64| time_from(btf_core::timefmt::from_ns(ns, scale).round_ties_even());
    let unit_l = strip(unit).to_lowercase();
    let native = matches!(unit_l.as_str(), "" | "trace" | "tu" | "native");
    if let Value::String(s) = raw {
        let t = strip(s);
        let bad = || format!("bad time {}", str_repr(s));
        if t.is_empty() {
            return Err("empty time".into());
        }
        let has_unit = t.chars().any(char::is_alphabetic);
        if native {
            return match parse_ns(t) {
                Some(ns) if has_unit => Ok(from(ns)),
                _ => demo::float(t).filter(|f| f.is_finite()).map(|f| time_from(f.round_ties_even())).ok_or_else(bad),
            };
        }
        let t = if has_unit { t.to_string() } else { format!("{t} {unit_l}") };
        return parse_ns(&t).map(from).ok_or_else(bad);
    }
    let v = match raw {
        Value::Bool(b) => f64::from(u8::from(*b)),
        v => v.as_f64().ok_or_else(|| format!("bad time {}", py_str(v)))?,
    };
    let mult = match unit_l.as_str() {
        _ if native => return Ok(time_from(v.round_ties_even())),
        "s" | "sec" | "secs" | "second" | "seconds" => 1e9,
        "ms" | "msec" | "millisecond" | "milliseconds" => 1e6,
        "us" | "µs" | "μs" | "usec" | "microsecond" | "microseconds" => 1e3,
        "ns" | "nsec" | "nanosecond" | "nanoseconds" => 1.0,
        _ => return Err(format!("unknown time unit {}", str_repr(unit))),
    };
    Ok(from(v * mult))
}

/// `_demo_parse_times_payload`
fn times(p: &Value, scale: &str) -> Result<Vec<i64>, String> {
    let unit = text(p, &["unit"]);
    let raw = p.get("times").or_else(|| p.get("timestamps")).filter(|v| !v.is_null()).or_else(|| p.get("time"));
    let parts: Vec<Value> = match raw {
        Some(Value::String(s)) => s.replace(';', ",").split(',').map(strip).filter(|t| !t.is_empty()).map(Value::from).collect(),
        Some(Value::Array(a)) => a.clone(),
        None | Some(Value::Null) => vec![],
        Some(v) => vec![v.clone()],
    };
    if parts.is_empty() {
        return Err("cursors requires times=".into());
    }
    parts.iter().map(|v| time_value(v, &unit, scale)).collect()
}

/// `_demo_parse_range_payload`
fn range(p: &Value, scale: &str) -> Result<(i64, i64), String> {
    let (a, b) = match (p.get("start"), p.get("end")) {
        (Some(a), Some(b)) => {
            let unit = text(p, &["unit"]);
            (time_value(a, &unit, scale)?, time_value(b, &unit, scale)?)
        }
        _ => match times(p, scale)?[..] {
            [a, .., b] => (a, b),
            _ => return Err("zoom_range needs start/end or two times".into()),
        },
    };
    Ok((a.min(b), a.max(b)))
}

/// `_normalize_settings_page`
fn settings_page(raw: &str) -> &'static str {
    let low = raw.to_lowercase();
    ["AI", "Display", "Layout"].into_iter().find(|p| low.contains(&p.to_lowercase())).unwrap_or("Appearance")
}

/// What an action returns, and when.
enum Done {
    Now(Value),
    After(Until, Value),
}

const NO_TRACE: &str = "No trace loaded";

impl BtfApp {
    // ------------------------------------------------------------ frame

    /// Before anything is drawn: animations, then the next action.
    pub(crate) fn demo_frame(&mut self, ctx: &egui::Context) {
        self.demo_start_api(ctx);
        self.demo_zoom_step();
        let mut busy = self.demo.advance();
        if let Some((until, ..)) = &self.demo.waiting {
            let over = match until {
                Until::Fade => self.demo.caption.fade.is_none(),
                Until::Zoom => self.demo.zoom.is_none(),
                Until::Time(t) => Instant::now() >= *t,
            };
            if over {
                let (_, _, v, reply) = self.demo.waiting.take().unwrap();
                let _ = reply.send(Ok(v));
            }
        }
        while self.demo.waiting.is_none() {
            let Some(m) = self.demo.next.take().or_else(|| self.demo.rx.try_recv().ok()) else { break };
            if m.run != 0 && self.demo.run.as_ref().is_none_or(|r| r.id != m.run) {
                continue; // of a demo that was stopped: the player is told by the lost reply
            }
            if !self.demo_message(ctx, m) {
                break;
            }
        }
        self.demo_poll_end();
        if let Some(r) = &self.demo.run {
            let left = ARM * self.demo.time_scale - r.started.elapsed().as_secs_f64();
            if left > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(left + 0.01));
            }
        }
        busy |= self.demo.waiting.is_some() || self.demo.next.is_some() || self.demo.zoom.is_some() || self.demo.caption.fade.is_some() || self.demo.pointer.glide.is_some();
        if busy {
            ctx.request_repaint();
        }
        clear_marks(ctx);
    }

    /// False when the window has to be drawn before the next message.
    fn demo_message(&mut self, ctx: &egui::Context, m: Msg) -> bool {
        let Msg { run, req } = m;
        match req {
            Req::Window(reply) => {
                let s = ctx.content_rect().size();
                let _ = reply.send((s.x.max(1.0).into(), s.y.max(1.0).into()));
                true
            }
            Req::Target(name, reply) => {
                let _ = reply.send(target_at(ctx, &name).map(|p| (p.x as i64, p.y as i64)));
                true
            }
            Req::Toast(t, error) => {
                self.status(t, if error { 6000 } else { 4000 });
                true
            }
            Req::Move(to, seconds, done) => {
                if let Some(g) = self.demo.pointer.glide.take() {
                    let _ = g.done.send(());
                }
                let from = self.demo.pointer.at.unwrap_or(to);
                let seconds = if from == to { 0.0 } else { seconds };
                self.demo.pointer.glide = Some(Glide { from, to, t0: Instant::now(), seconds, done });
                self.demo.advance();
                false
            }
            Req::Click(at, reply) => {
                // Never the demo's own buttons.
                if !self.demo.banner.contains(at) {
                    let press = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                    self.demo.clicks.push_back(vec![Event::PointerMoved(at)]);
                    self.demo.clicks.push_back(vec![press(true)]);
                    self.demo.clicks.push_back(vec![press(false)]);
                }
                let _ = reply.send(());
                false
            }
            Req::Escape(reply) => {
                self.demo_press_escape();
                let _ = reply.send(());
                false
            }
            Req::Api(p, reply) => {
                if self.demo.zoom.is_some() && needs_still_view(&p) {
                    self.demo.next = Some(Msg { run, req: Req::Api(p, reply) });
                    return false;
                }
                match self.demo_op(ctx, &p) {
                    Ok(Done::Now(v)) => {
                        let _ = reply.send(Ok(v));
                    }
                    Ok(Done::After(until, v)) => self.demo.waiting = Some((until, run, v, reply)),
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
                false
            }
        }
    }

    // ------------------------------------------------------------ zoom

    /// `_ai_zoom_to_range`: 5 % wider than asked, animated.
    fn demo_zoom(&mut self, a: i64, b: i64) {
        let Some(d) = self.doc_mut() else { return };
        let (lo, hi) = (a.min(b), a.max(b));
        if lo == hi {
            return;
        }
        let pad = 1.max(((hi - lo) as f64 * 0.05) as i64);
        let (lo, hi) = ((lo - pad).max(d.trace.time_min), (hi + pad).min(d.trace.time_max));
        if lo < hi {
            let from = d.tpp;
            self.demo.zoom = Some(ZoomAnim { lo, hi, from, t0: Instant::now() });
            self.demo_zoom_step();
        }
    }

    fn demo_zoom_step(&mut self) {
        let Some(z) = &self.demo.zoom else { return };
        let (lo, hi, from) = (z.lo, z.hi, z.from);
        let len = ZOOM * self.demo.time_scale;
        let t = if len <= 0.0 { 1.0 } else { (z.t0.elapsed().as_secs_f64() / len).min(1.0) };
        let Some(d) = self.doc_mut() else {
            self.demo.zoom = None;
            return;
        };
        let to = ((hi - lo) as f64 / f64::from((d.vp_w - d.label_width).max(100.0))).max(d.tpp_min);
        if t >= 1.0 || (to - from).abs() < 1e-6 {
            d.zoom_to_range(lo as f64, hi as f64);
            self.demo.zoom = None;
            return;
        }
        let te = 1.0 - (1.0 - t) * (1.0 - t);
        d.fit_mode = false;
        d.tpp = from + (to - from) * te;
        d.t0 = ((lo + hi).div_euclid(2)) as f64 - f64::from(d.time_px()) * d.tpp / 2.0;
        d.clamp_view();
    }

    // ------------------------------------------------------------ actions

    fn demo_scale(&self) -> Result<String, String> {
        self.doc().map(|d| d.trace.time_scale.clone()).ok_or_else(|| NO_TRACE.into())
    }

    /// `_demo_handle`
    fn demo_op(&mut self, ctx: &egui::Context, p: &Value) -> Result<Done, String> {
        let op = strip(&text(p, &["op"])).to_lowercase();
        let max = self.cfg.max_cursors.max(1);
        let now = |v: Value| Ok(Done::Now(v));
        match op.as_str() {
            "ping" | "health" => now(json!({"ready": self.has_trace(), "file": self.doc().map(|d| d.path.clone()).unwrap_or_default()})),
            "highlight" => {
                let task = text(p, &["task", "name"]);
                crate::ai_panel::highlight(self, &task);
                now(json!({"task": task}))
            }
            "clear_highlight" => {
                crate::ai_panel::highlight(self, "");
                now(json!({}))
            }
            "tab_nav" => {
                self.cycle_task(on(p.get("forward"), true));
                now(json!({}))
            }
            "cursors" => {
                let mut t = times(p, &self.demo_scale()?)?;
                t.truncate(max);
                if p.get("limit").is_some() {
                    self.limit_to_cursors = on(p.get("limit"), false);
                }
                if let Some(d) = self.doc_mut() {
                    d.cursors = t.clone();
                }
                let out = json!({"cursors": t});
                if on(p.get("zoom"), false) && t.len() >= 2 {
                    self.demo_zoom(t[0], t[t.len() - 1]);
                    return Ok(Done::After(Until::Zoom, out));
                }
                now(out)
            }
            "clear_cursors" | "clear_bookmarks" | "clear_annotations" => {
                if let Some(d) = self.doc_mut() {
                    match op.as_str() {
                        "clear_cursors" => d.clear_cursors(),
                        "clear_bookmarks" if !d.bookmarks.is_empty() => {
                            d.push_undo();
                            d.bookmarks.clear();
                        }
                        "clear_annotations" if !d.annotations.is_empty() => {
                            d.push_undo();
                            d.annotations.clear();
                        }
                        _ => {}
                    }
                }
                now(json!({}))
            }
            "zoom_range" => {
                let (lo, hi) = range(p, &self.demo_scale()?)?;
                self.demo_zoom(lo, hi);
                now(json!({"start": lo, "end": hi}))
            }
            "zoom_view" | "full_view" | "zoom_full" | "fit" | "zoom_1to1" | "1to1" | "zoom_in" | "zoom_out" => {
                if let Some(d) = self.doc_mut() {
                    match op.as_str() {
                        "fit" if d.cursors.len() >= 2 => {
                            d.zoom_to_cursors();
                        }
                        "zoom_1to1" | "1to1" => d.zoom_1to1(),
                        "zoom_in" => d.zoom_center(1.0 / 0.7),
                        "zoom_out" if d.at_fit() => {}
                        "zoom_out" => {
                            let mid = d.cursors.iter().min().zip(d.cursors.iter().max()).filter(|_| d.cursors.len() >= 2).map(|(a, b)| (a + b).div_euclid(2));
                            d.zoom_center(1.0 / 1.43);
                            if let Some(m) = mid {
                                d.center_on(m as f64);
                            }
                        }
                        _ => d.zoom_fit(),
                    }
                }
                now(json!({}))
            }
            "limit" => {
                self.limit_to_cursors = on(p.get("on").or_else(|| p.get("enabled")).or_else(|| p.get("limit")), true);
                now(json!({"limit": self.limit_to_cursors}))
            }
            "stats_section" => self.demo_stats_section(p),
            "jump_wcet" => self.demo_jump_wcet(&text(p, &["task", "name"])).map(Done::Now),
            "move_view" | "move_viewport" | "pan_view" => self.demo_move_view(p).map(Done::Now),
            "show_message" => {
                let t = strip(&text(p, &["text", "message"])).to_string();
                self.demo.drop_caption();
                let out = json!({"shown": !t.is_empty()});
                if t.is_empty() {
                    return now(out);
                }
                self.demo.caption.text = t;
                self.demo.fade_to(1.0);
                Ok(Done::After(Until::Fade, out))
            }
            "clear_message" => {
                if on(p.get("animate"), true) && !self.demo.caption.text.is_empty() {
                    self.demo.fade_to(0.0);
                    return Ok(Done::After(Until::Fade, json!({})));
                }
                self.demo.drop_caption();
                now(json!({}))
            }
            "panel" => {
                let name = text(p, &["name", "tab"]);
                self.demo_panel(if name.is_empty() { "stats" } else { &name }).map(Done::Now)
            }
            "target" => {
                let at = target_at(ctx, &text(p, &["name", "target"]))?;
                let win = ctx.input(|i| i.viewport().inner_rect).map_or(Pos2::ZERO, |r| r.min);
                let at = win + at.to_vec2();
                now(json!({"x": at.x as i64, "y": at.y as i64}))
            }
            "focus_widget" | "set_text" | "press_enter" => {
                let name = strip(&text(p, &["target", "name"])).to_lowercase();
                if matches!(name.as_str(), "stats_find" | "stats_section_find") {
                    match op.as_str() {
                        "focus_widget" => self.stats.find_focus = true,
                        "set_text" => self.stats.find = text(p, &["text"]),
                        _ => self.stats.pick_found(),
                    }
                }
                now(json!({}))
            }
            "view_mode" | "view" => {
                let raw = text(p, &["mode", "name"]);
                let key = strip(if raw.is_empty() { "task" } else { &raw }).to_lowercase();
                if key != "task" && key != "core" {
                    return Err(format!("view_mode must be task or core, got {}", str_repr(&raw)));
                }
                self.set_view_mode(key == "core");
                let scene = if self.doc().is_some_and(|d| d.core_view) || (self.doc().is_none() && key == "core") { "core" } else { "task" };
                now(json!({"view_mode": key, "scene": scene}))
            }
            "cpu_load" | "load" => {
                self.show_cpu_load = on(p.get("on").or_else(|| p.get("enabled")).or_else(|| p.get("show")), true);
                now(json!({"cpu_load": self.show_cpu_load}))
            }
            "analysis" => {
                if wants_open(p) {
                    self.open_analysis();
                    return now(json!({"analysis": "opening"}));
                }
                let found = self.close_analysis();
                now(json!({"analysis": "closed", "found": found}))
            }
            "notebook" | "investigation_notebook" => {
                if !wants_open(p) {
                    let found = self.nb.dlg.as_mut().map(|d| d.open = false).is_some();
                    return now(json!({"notebook": "closed", "found": found}));
                }
                self.open_investigation_notebook();
                let scaffold = on(p.get("scaffold"), false) || strip(&text(p, &["action"])).to_lowercase() == "scaffold";
                let done = scaffold && self.notebook_add_findings();
                now(json!({"notebook": "open", "scaffolded": done}))
            }
            "heatmap" | "chord" | "corridor" | "migration_heatmap" => {
                let default = if op == "chord" { "chord" } else { "heatmap" };
                let mode = strip(&text(p, &["mode"])).to_lowercase();
                let mode = if mode == "heatmap" || mode == "chord" { mode.as_str() } else { default };
                if wants_open(p) {
                    self.open_inspector(mode);
                    return now(json!({"heatmap": "opening", "mode": mode}));
                }
                let found = self.inspector.open;
                self.inspector.close();
                now(json!({"heatmap": "closed", "found": found}))
            }
            "tick_dist" | "tick_distribution" => {
                // Only `close=` and `action=` count here.
                let mut q = p.clone();
                if let Some(o) = q.as_object_mut() {
                    o.remove("open");
                }
                if !wants_open(&q) {
                    self.plot.close();
                    return now(json!({"tick_dist": "closed"}));
                }
                self.focus_stats();
                self.open_plot("tick", "__tick_dist__");
                now(json!({"tick_dist": "opening"}))
            }
            "find" => {
                let q = if on(p.get("clear"), false) { String::new() } else { text(p, &["query", "text", "q"]) };
                let next = !q.is_empty() && on(p.get("next"), true);
                self.focus_find();
                if let Some(d) = self.doc_mut() {
                    d.find_query = q.clone();
                    crate::panels::recompute_find(d);
                    if next {
                        crate::panels::find_step(d, true);
                    }
                }
                now(json!({"query": q, "cleared": q.is_empty(), "next": next}))
            }
            "settings" => {
                if !wants_open(p) {
                    crate::settings_dialog::cancel(self, ctx);
                    return now(json!({"settings": "closing"}));
                }
                let page = settings_page(&text(p, &["page", "name"]));
                self.open_settings_at(page);
                now(json!({"settings": page}))
            }
            "ui" | "command" => {
                let action = strip(&text(p, &["action", "name", "command"])).to_lowercase();
                if matches!(action.as_str(), "" | "ui" | "command") {
                    return Err("ui/command requires action=".into());
                }
                let mut q = p.as_object().cloned().unwrap_or_default();
                q.remove("action");
                q.insert("op".into(), action.into());
                self.demo_op(ctx, &q.into())
            }
            _ if op.starts_with('_') && std::env::var_os("BTF_VIEWER_TEST_STATE").is_some() => self.demo_test_op(ctx, &op, p),
            _ => Err(format!("unknown demo op {}", str_repr(&op))),
        }
    }

    /// `_demo_panel`
    fn demo_panel(&mut self, name: &str) -> Answer {
        let key = strip(name).to_lowercase();
        match key.as_str() {
            "stats" | "statistics" => self.focus_stats(),
            "ai" if !self.ai_feature_enabled() => self.open_settings_at("AI"),
            "ai" => {
                self.show_ai = true;
                self.focus_tab(RightTab::Ai);
            }
            "find" | "search" => {
                self.focus_find();
                if let Some(d) = self.doc_mut() {
                    crate::panels::recompute_find(d);
                }
            }
            "marks" | "mark" => {
                self.show_marks = true;
                self.focus_tab(RightTab::Marks);
            }
            "legend" => {
                self.show_legend = true;
                self.focus_tab(RightTab::Legend);
            }
            _ => return Err(format!("unknown panel {}", str_repr(name))),
        }
        Ok(json!({"panel": key}))
    }

    /// `_demo_stats_section`
    fn demo_stats_section(&mut self, p: &Value) -> Result<Done, String> {
        self.focus_stats();
        let ids: Vec<String> = match p.get("id").or_else(|| p.get("ids")).or_else(|| p.get("section")) {
            Some(Value::Array(a)) => a.iter().map(|v| strip(&py_str(v)).to_string()).filter(|s| !s.is_empty()).collect(),
            _ => text(p, &[["id", "ids", "section"].into_iter().find(|k| p.get(k).is_some()).unwrap_or("id")])
                .replace(';', ",")
                .split(',')
                .map(|s| strip(s).to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        };
        let expand = on(p.get("expand"), true);
        let others = on(p.get("collapse_others"), !ids.is_empty());
        let mut scroll = strip(&text(p, &["scroll"])).to_lowercase();
        if scroll.is_empty() && expand && !ids.is_empty() {
            scroll = "section".into();
        }
        self.stats.fold(&ids, expand, others);
        let out = json!({"ids": ids, "expand": expand, "collapse_others": others, "scroll": scroll});
        if matches!(scroll.as_str(), "top" | "0" | "start") {
            self.stats.scroll_to_top();
        } else if !scroll.is_empty() && expand && !ids.is_empty() {
            let known = |s: &str| crate::stats_catalog::SECTIONS.contains(&s);
            let focus = if !matches!(scroll.as_str(), "section" | "focus" | "1" | "true" | "yes") && (known(&scroll) || ids.contains(&scroll)) { &scroll } else { &ids[0] };
            if known(focus) {
                self.stats.scroll_to_section(focus);
                let t = Instant::now() + Duration::from_secs_f64(SECTION * self.demo.time_scale);
                return Ok(Done::After(Until::Time(t), out));
            }
        }
        Ok(Done::Now(out))
    }

    fn demo_task(&self, name: &str) -> Option<String> {
        let d = self.doc()?;
        let mut names: Vec<String> = d.trace.tasks.clone();
        names.extend(d.trace.seg_map_by_merge_key.keys().cloned());
        exec_trace::resolve_task_key(name, &names).map(|s| s.to_string())
    }

    /// `_demo_jump_wcet`
    fn demo_jump_wcet(&mut self, task: &str) -> Answer {
        if !self.has_trace() {
            return Err(NO_TRACE.into());
        }
        let key = strip(task);
        if key.is_empty() {
            return Err("jump_wcet requires task=".into());
        }
        let found = self.demo_task(key).ok_or_else(|| format!("unknown task {}", str_repr(key)))?;
        let mk = task_merge_key(&found);
        crate::ai_panel::highlight(self, &found);
        let d = self.doc_mut().unwrap();
        let trace = d.trace.clone();
        let segs = trace.seg_map_by_merge_key.get(&mk).map(Vec::as_slice).unwrap_or_default();
        let Some(s) = btf_core::stats::timing::find_wcet_segment(segs, None, None, Some(&trace)) else {
            return Ok(json!({"task": found, "found": false}));
        };
        let core = s.core.to_string();
        d.center_on(s.start as f64);
        d.reveal = Some(Reveal::Task { mk: mk.clone(), core: d.core_view.then(|| core.clone()) });
        d.reveal_how = RevealHow::Center;
        d.locked_segment = Some(SegKey { mk, start: s.start, end: s.end, core });
        self.demo_zoom(s.start, s.end);
        Ok(json!({"task": found, "found": true, "start": s.start, "end": s.end}))
    }

    /// `_demo_move_view`
    fn demo_move_view(&mut self, p: &Value) -> Answer {
        let scale = self.demo_scale()?;
        let task = strip(&text(p, &["task", "name"])).to_string();
        let raw = p.get("time").or_else(|| p.get("ns")).or_else(|| p.get("at"));
        let empty = match raw {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => strip(s).is_empty(),
            _ => false,
        };
        let omitted = empty || p.get("time_omitted").is_some_and(btf_core::ai::truthy);
        let found = if task.is_empty() { None } else { self.demo_task(&task) };
        let mk = found.as_deref().map(task_merge_key);
        let given = if omitted { None } else { Some(time_value(raw.unwrap(), &text(p, &["unit"]), &scale)?) };
        let d = self.doc_mut().unwrap();
        if let (Some(mk), true) = (&mk, d.core_view) {
            if let Some(core) = d.core_of_task(mk) {
                d.cpu_collapsed.remove(&core);
                d.expanded_cores.insert(core);
            }
        }
        let ns = match (given, &mk) {
            (Some(t), _) => Some(t).filter(|t| *t > d.trace.time_min),
            (None, Some(mk)) => d.trace.seg_map_by_merge_key.get(mk).and_then(|s| s.iter().map(|s| s.start).min()),
            _ => None,
        };
        match ns {
            Some(t) => d.center_on(t as f64),
            None if !d.at_fit() => {
                d.t0 = d.trace.time_min as f64;
                d.clamp_view();
            }
            None => {}
        }
        if let Some(mk) = mk {
            d.show_task_row(&mk, RevealHow::Center);
        } else if ns.is_none() {
            d.scroll_y = 0.0;
        }
        Ok(json!({"time": ns, "align_left": ns.is_none(), "task": found.unwrap_or(task)}))
    }

    /// `_demo_press_escape`: closes the windows a tour opens.
    fn demo_press_escape(&mut self) {
        if let Some(ctx) = self.egui_ctx.clone() {
            crate::settings_dialog::cancel(self, &ctx);
        }
        self.close_analysis();
        self.close_help_dialogs();
        self.snap = None;
    }

    // ------------------------------------------------------------ start / stop

    /// `_preferred_demo_voice_lang`
    fn demo_voice(&self) -> String {
        let env = std::env::var("BTFVIEWER_DEMO_LANG").unwrap_or_default();
        [strip(&env).to_string(), self.rc.get("demo", "voice_lang")].into_iter().find(|s| !s.is_empty()).unwrap_or_else(system_locale)
    }

    /// Plays `xml` once its trace is on screen.
    pub(crate) fn demo_queue(&mut self, xml: String, trace: String, ai_case: Option<Value>) {
        self.demo.pending = Some(Pending { xml, ai_case, trace: trace.clone() });
        self.open_first(trace);
        self.start_pending_demo();
    }

    #[cfg(test)]
    pub(crate) fn demo_is_pending(&self) -> bool {
        self.demo.pending.is_some()
    }

    pub(crate) fn drop_pending_demo(&mut self, path: &str) {
        self.demo.pending.take_if(|p| p.trace == path);
    }

    /// `_start_pending_demo`
    pub(crate) fn start_pending_demo(&mut self) {
        let active = self.doc().map(|d| d.path.clone());
        let Some(p) = self.demo.pending.take_if(|p| Some(&p.trace) == active.as_ref()) else { return };
        let Some(ctx) = self.egui_ctx.clone() else { return };
        self.stop_demo();
        if let Some(case) = &p.ai_case {
            crate::ai_panel::restore_ai_case(self, case);
        }
        self.demo.runs += 1;
        let id = self.demo.runs;
        let link = Link { tx: self.demo.tx.clone(), run: id, ctx: ctx.clone() };
        let wake = Box::new(move || ctx.request_repaint());
        let mut runner = match Runner::new(link, Path::new(&p.xml), &self.demo_voice(), (self.demo.audio)(), wake, self.demo.time_scale) {
            Ok(r) => r,
            Err(e) => return self.status(format!("Demo failed: {e}"), 6000),
        };
        let ctl = runner.control();
        let thread = std::thread::Builder::new().name("btf-inapp-demo".into()).spawn(move || {
            runner.run();
        });
        match thread {
            Ok(t) => self.demo.run = Some(Running { id, ctl, thread: Some(t), started: Instant::now(), esc_at: None, skip_at: None }),
            Err(e) => self.status(format!("Demo failed: {e}"), 6000),
        }
    }

    /// `_stop_inapp_demo`
    pub(crate) fn stop_demo(&mut self) {
        let Some(mut r) = self.demo.run.take() else { return };
        r.ctl.stop();
        // Its open questions get no answer, so the player ends right away.
        self.demo.waiting.take_if(|w| w.1 == r.id);
        self.demo.next.take_if(|m| m.run == r.id);
        self.demo_cleanup();
        while let Ok(m) = self.demo.rx.try_recv() {
            if m.run == 0 {
                self.demo.next.get_or_insert(m);
            }
        }
        if let Some(t) = r.thread.take().filter(|t| t.is_finished()) {
            let _ = t.join();
        }
    }

    fn demo_cleanup(&mut self) {
        let shown = self.demo.pointer.at.is_some();
        self.demo.hide_pointer();
        self.demo.drop_caption();
        self.demo.clicks.clear();
        self.demo.banner = Rect::NOTHING;
        if shown {
            // The real mouse is the pointer again.
            self.demo.hover = Some(self.demo.mouse);
        }
        if let Some(c) = &self.egui_ctx {
            c.request_repaint();
        }
    }

    /// `_on_demo_thread_done`
    fn demo_poll_end(&mut self) {
        let Some(r) = &self.demo.run else { return };
        // Ended, and asked before the outcome: it is there by now, unless the
        // player broke off.
        let gone = r.thread.as_ref().is_some_and(|t| t.is_finished());
        let broke = || gone.then(|| Outcome::Failed("the player stopped unexpectedly".into()));
        let Some(out) = r.ctl.shown().outcome.or_else(broke) else {
            if let Some(c) = &self.egui_ctx {
                c.request_repaint_after(Duration::from_millis(500));
            }
            return;
        };
        self.demo.run = None;
        self.demo_cleanup();
        match out {
            Outcome::Finished => self.status("Demo finished", 4000),
            Outcome::Failed(e) => self.status(format!("Demo failed: {e}"), 6000),
            Outcome::Stopped => {}
        }
    }

    /// `_on_open_guided_demo`: the tour that comes with the viewer.
    pub(crate) fn open_guided_demo(&mut self) {
        let Some(p) = bundled_tour() else {
            return self.show_info(
                "Guided Demo",
                "The guided demo pack was not found next to this build.\n\nGet it by dropping demos/demo_8cores/ (or a packed demo_8cores.btfw) onto the window, or run:  make -C BTFViewer demo",
            );
        };
        self.stop_demo();
        self.open_file(p.to_string_lossy().into_owned());
    }

    // ------------------------------------------------------------ input

    /// Before a frame reads its input: the demo's keys, its pointer, and the
    /// real mouse, which takes over as soon as it moves.
    pub(crate) fn demo_input(&mut self, raw: &mut egui::RawInput) {
        let mut moved = false;
        for e in &raw.events {
            match e {
                Event::PointerMoved(p) => {
                    moved |= self.demo.mouse.is_none_or(|m| m.distance(*p) > 0.5);
                    self.demo.mouse = Some(*p);
                }
                Event::PointerGone => self.demo.mouse = None,
                _ => {}
            }
        }
        if self.demo.pointer.at.is_some() {
            if moved {
                self.demo.hide_pointer();
                self.demo.hover = None;
            } else {
                raw.events.retain(|e| !matches!(e, Event::PointerGone | Event::PointerMoved(_)));
            }
        }
        if self.demo.running() {
            let (mut esc, mut space) = (false, false);
            raw.events.retain(|e| match e {
                Event::Key { key: Key::Escape, pressed, repeat, .. } => {
                    esc |= pressed & !repeat;
                    false
                }
                Event::Key { key: Key::Space, pressed, repeat, .. } => {
                    space |= pressed & !repeat;
                    false
                }
                Event::Text(t) => t != " ",
                _ => true,
            });
            if esc {
                self.demo_escape();
            }
            if space && self.demo.armed() {
                if let Some(r) = &self.demo.run {
                    r.ctl.toggle_pause();
                }
            }
        }
        if let Some(events) = self.demo.clicks.pop_front() {
            self.demo.hover = None;
            raw.events.extend(events);
        } else if let Some(at) = self.demo.hover.take() {
            raw.events.push(at.map_or(Event::PointerGone, Event::PointerMoved));
        }
    }

    /// `_on_demo_escape`
    fn demo_escape(&mut self) {
        let Some(r) = &mut self.demo.run else { return };
        if r.esc_at.is_some_and(|t| t.elapsed().as_secs_f64() < 2.5) {
            self.stop_demo();
            self.status("Demo stopped", 4000);
        } else {
            r.esc_at = Some(Instant::now());
            self.status("Esc: press again to stop the demo", 2500);
        }
    }

    // ------------------------------------------------------------ painting

    /// `DemoStatusBanner`, as the first row of the central column.
    pub(crate) fn demo_banner(&mut self, root: &mut Ui) {
        let full = root.available_rect_before_wrap();
        self.demo.host = full;
        let Some(ctl) = self.demo.run.as_ref().map(|r| r.ctl.clone()) else { return };
        let s = ctl.shown();
        let armed = self.demo.armed();
        let h = if ctl.languages.list.len() > 1 { 34.0 } else { 30.0 };
        let pt = self.ui_font_pt();
        let px = |n: f32| (n * pt / 8.0).round_ties_even().max(9.0);
        let mut nav = 0i8;
        let mut voice = None;
        let mut pause = false;
        egui::Panel::top("demo_banner").frame(egui::Frame::new().fill(BG)).show_separator_line(false).resizable(false).exact_size(h).show(root, |ui| {
            let bar = ui.max_rect();
            self.demo.banner = bar;
            let mid = bar.center().y;
            let button = |i: usize, name, data, tip: &str, enabled: bool| {
                let r = Rect::from_min_size(Pos2::new(bar.left() + 10.0 + 26.0 * i as f32, mid - 11.0), Vec2::splat(22.0));
                let resp = ui.interact(r, ui.scope_id().with(("demo_nav", i)), if enabled { Sense::click() } else { Sense::hover() });
                if enabled && resp.hovered() {
                    ui.painter().rect_filled(r, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36));
                }
                let c = if enabled { FG } else { FG.gamma_multiply(0.5) };
                crate::icons::ic(name, data, c, 14.0).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(14.0)));
                resp.on_hover_text(tip).clicked() && enabled
            };
            use crate::icons_gen as ig;
            if button(0, "demo_prev", ig::IC_DEMO_PREV, "Previous section", armed && s.can_prev) {
                nav = -1;
            }
            pause = if s.paused { button(1, "demo_play", ig::IC_DEMO_PLAY, "Resume demo", armed) } else { button(1, "demo_pause", ig::IC_DEMO_PAUSE, "Pause demo", armed) };
            if button(2, "demo_next", ig::IC_DEMO_NEXT, "Next section", armed && s.can_next) {
                nav = 1;
            }
            let row = bar.shrink2(Vec2::new(10.0, 4.0));
            let line = |ui: &Ui, x: f32, right: f32, t: &str, size: f32| {
                let p = ui.painter().with_clip_rect(Rect::from_x_y_ranges(x..=right, bar.y_range()));
                crate::compare_dialog::qt_text(ui, &p, x, row, Align::Min, t, reg(size), FG);
            };
            let hint = if s.paused { "Paused · Esc twice to stop" } else { "Esc twice to stop" };
            let mut right = row.right() - adv(ui, hint, &reg(px(11.0))).ceil();
            line(ui, right, row.right(), hint, px(11.0));
            right -= 4.0;
            if ctl.languages.list.len() > 1 {
                let f = reg(px(11.0));
                let widest = ctl.languages.list.iter().map(|l| adv(ui, &l.label, &f)).fold(8.0 * adv(ui, "X", &f), f32::max);
                let w = widest.ceil() + COMBO_EXTRA;
                let r = Rect::from_min_size(Pos2::new(right - w, row.top()), Vec2::new(w, 26.0));
                voice = voice_combo(ui, r, &ctl, &s.lang, px(11.0));
                let lw = adv(ui, "Voice", &f).ceil();
                line(ui, r.left() - 4.0 - lw, r.left(), "Voice", px(11.0));
                right = r.left() - 4.0 - lw - 6.0 - 4.0;
            }
            line(ui, row.left() + 78.0, right, &s.status, px(12.0));
        });
        if pause {
            ctl.toggle_pause();
        }
        if nav != 0 {
            if let Some(r) = self.demo.run.as_mut().filter(|r| r.skip_at.is_none_or(|t| t.elapsed().as_secs_f64() >= 0.4)) {
                r.skip_at = Some(Instant::now());
                if nav < 0 { ctl.skip_prev() } else { ctl.skip_next() }
            }
        }
        if let Some(l) = voice {
            self.rc.set("demo", "voice_lang", &l);
            ctl.set_voice_lang(&l);
        }
    }

    /// The caption and the pointer, over everything else.
    pub(crate) fn demo_overlays(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if !self.demo.caption.text.is_empty() && self.demo.host.is_positive() {
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("demo_caption")));
            paint_caption(ui, &p, self.demo.host, &self.demo.caption.text, self.demo.caption.opacity);
        }
        if let Some(at) = self.demo.pointer.at {
            let p = ctx.layer_painter(LayerId::new(Order::Debug, Id::unique("demo_pointer")));
            paint_pointer(&p, at);
        }
    }
}

/// These run on a finished zoom only (`_ai_wait_zoom_anim`).
fn needs_still_view(p: &Value) -> bool {
    let mut op = strip(&text(p, &["op"])).to_lowercase();
    if op == "ui" || op == "command" {
        op = strip(&text(p, &["action", "name", "command"])).to_lowercase();
    }
    matches!(op.as_str(), "zoom_view" | "full_view" | "zoom_full" | "fit" | "zoom_1to1" | "1to1" | "zoom_in" | "zoom_out")
}

/// `QComboBox::sizeHint` beyond its text (measured: 88 px for 8 × "X").
const COMBO_EXTRA: f32 = 32.0;

fn voice_combo(ui: &mut Ui, r: Rect, ctl: &Control, cur: &str, px: f32) -> Option<String> {
    let resp = ui.interact(r, ui.scope_id().with("demo_voice"), Sense::click());
    ui.painter().rect(r.shrink(0.5), 3.5, COMBO_BG, Stroke::new(1.0, LINE), StrokeKind::Middle);
    let label = ctl.languages.list.iter().find(|l| l.id == cur).map_or("", |l| l.label.as_str());
    let tr = Rect::from_min_max(Pos2::new(r.left() + 7.0, r.top()), Pos2::new(r.right() - 17.0, r.bottom()));
    crate::compare_dialog::qt_text(ui, &ui.painter().with_clip_rect(tr), tr.left(), tr, Align::Min, label, reg(px), FG);
    let mut picked = None;
    let frame = egui::Frame::new().fill(COMBO_BG).stroke(Stroke::new(1.0, LINE)).inner_margin(2);
    egui::Popup::menu(&resp).frame(frame).gap(0.0).width(r.width()).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for l in &ctl.languages.list {
            let (ir, item) = ui.allocate_exact_size(Vec2::new(r.width() - 6.0, (1.7 * px).round() + 8.0), Sense::click());
            let hot = item.hovered() || (l.id == cur && !ui.rect_contains_pointer(ui.max_rect()));
            if hot {
                ui.painter().rect_filled(ir, 0.0, LINE);
            }
            let c = if hot { Color32::WHITE } else { FG };
            crate::compare_dialog::qt_text(ui, ui.painter(), ir.left() + 8.0, ir, Align::Min, &l.label, reg(px), c);
            if item.clicked() {
                picked = Some(l.id.clone());
            }
        }
    });
    picked.filter(|l| l != cur)
}

/// The lines of a caption, as wide as a word-wrapped `QLabel` makes itself.
fn caption_lines(ui: &Ui, text: &str, max_w: f32) -> (Vec<String>, f32) {
    let f = reg(CAPTION_PX);
    let wrap = |w: f32| -> (Vec<String>, f32) {
        let g = ui.painter().layout(text.to_string(), f.clone(), Color32::WHITE, w);
        let lines: Vec<String> = g.rows.iter().map(|r| r.row.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_string()).collect();
        let w = lines.iter().map(|l| adv(ui, l, &f)).fold(0.0, f32::max);
        (lines, w)
    };
    // `QLabelPrivate::sizeForWidth`: 80 average letters, less for short texts.
    let w = max_w.min(80.0 * adv(ui, "x", &f).max(8.0));
    let mut out = wrap(w);
    if out.0.len() < 4 && out.1 > (w / 2.0).floor() {
        out = wrap((w / 2.0).floor());
    }
    if out.0.len() < 2 && out.1 > (w / 4.0).floor() {
        out = wrap((w / 4.0).floor());
    }
    out
}

/// `font-size: 14pt` at 72 dpi.
const CAPTION_PX: f32 = 14.0;

fn paint_caption(ui: &Ui, p: &egui::Painter, host: Rect, text: &str, opacity: f32) {
    let max_w = (host.width() - 48.0).clamp(120.0, 640.0);
    let (lines, w) = caption_lines(ui, text, max_w);
    let lh = crate::compare_dialog::qt_line_h(ui, CAPTION_PX);
    let size = Vec2::new(w.ceil() + 40.0, lines.len() as f32 * lh + 32.0);
    let r = Rect::from_min_size((host.center() - size / 2.0).round(), size);
    let c = |r, g, b, a: f32| Color32::from_rgba_unmultiplied(r, g, b, (a * opacity * 255.0).round() as u8);
    p.rect(r, 9.0, c(20, 28, 38, 0.88), Stroke::new(1.0, c(0x4a, 0x6a, 0x8a, 1.0)), StrokeKind::Inside);
    let mid = r.left() + 16.0 + w.ceil() / 2.0;
    for (i, l) in lines.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(r.left(), r.top() + 16.0 + i as f32 * lh), Vec2::new(size.x, lh));
        crate::compare_dialog::qt_text(ui, p, mid, row, Align::Center, l, reg(CAPTION_PX), c(0xe8, 0xf4, 0xff, 1.0));
    }
}

fn paint_pointer(p: &egui::Painter, at: Pos2) {
    let v = |x: f32, y: f32| at + Vec2::new(x, y);
    let outline = [v(5.0, 3.2), v(5.0, 20.6), v(9.5, 16.0), v(12.4, 22.9), v(14.8, 21.9), v(11.9, 15.1), v(18.0, 15.1)];
    let fill = Color32::from_rgba_unmultiplied(255, 255, 255, 245);
    // The shape is not convex: the arrow head and the shaft by themselves.
    p.add(egui::Shape::convex_polygon(vec![outline[0], outline[6], outline[5], outline[2], outline[1]], fill, Stroke::NONE));
    p.add(egui::Shape::convex_polygon(vec![outline[2], outline[5], outline[4], outline[3]], fill, Stroke::NONE));
    p.add(egui::Shape::closed_line(outline.to_vec(), Stroke::new(1.0, Color32::from_rgba_unmultiplied(17, 17, 17, 230))));
}

fn system_locale() -> String {
    if cfg!(target_os = "macos") {
        // Apps started from the Finder have no LANG.
        let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output();
        if let Ok(o) = out {
            let s = strip(&String::from_utf8_lossy(&o.stdout)).to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|s| !s.is_empty()).unwrap_or_default()
}

/// `demos/demo_8cores` of a source tree, or the packed demo of a build.
fn bundled_tour() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let roots = exe.ancestors().skip(1).take(6).flat_map(|a| [a.to_path_buf(), a.join("BTFViewer")]).collect::<Vec<_>>();
    let files = ["demos/demo_8cores/demo/script.xml", "demos/demo_8cores/demo_8cores.xml", "builds/demo_8cores.btfw"];
    roots.iter().flat_map(|r| files.iter().map(move |f| r.join(f))).find(|p| p.is_file())
}

// ---------------------------------------------------------------- localhost API

const LOCALHOST: &str = "127.0.0.1";
const MAX_BODY: usize = 1 << 20;

fn api_enabled() -> bool {
    matches!(strip(&std::env::var("BTFVIEWER_DEMO_API").unwrap_or_default()).to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

impl BtfApp {
    /// `start_demo_api`: only with `BTFVIEWER_DEMO_API=1`, on this computer.
    fn demo_start_api(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.demo.api_started, true) || !api_enabled() {
            return;
        }
        let wanted = std::env::var("BTFVIEWER_DEMO_API_PORT").ok().and_then(|p| strip(&p).parse::<u16>().ok()).unwrap_or(8765);
        let tries = (0..32u16).filter_map(|i| wanted.checked_add(i)).chain([0]);
        let Some(server) = tries.into_iter().find_map(|p| std::net::TcpListener::bind((LOCALHOST, p)).ok()) else { return };
        let port = server.local_addr().map_or(0, |a| a.port());
        if port == wanted {
            println!("[demo-api] listening on {LOCALHOST}:{port}");
        } else {
            println!("[demo-api] port {wanted} busy; listening on {LOCALHOST}:{port}");
        }
        let (tx, ctx) = (self.demo.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            for c in server.incoming().flatten() {
                let link = Link { tx: tx.clone(), run: 0, ctx: ctx.clone() };
                std::thread::spawn(move || serve(c, link));
            }
        });
    }
}

fn serve(stream: std::net::TcpStream, mut link: Link) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(read) = stream.try_clone() else { return };
    let (code, body) = answer(&mut BufReader::new(read), &mut link);
    let body = dumps(&body, Opts { compact: false, indent: None, ensure_ascii: true });
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let head = format!("HTTP/1.0 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
    let mut w = &stream;
    let _ = w.write_all(head.as_bytes()).and_then(|_| w.write_all(body.as_bytes()));
}

fn answer(r: &mut impl BufRead, link: &mut Link) -> (u16, Value) {
    let fail = |code, e: String| (code, json!({"ok": false, "error": e}));
    let mut line = String::new();
    // Request line and headers, with an end to what is read of them.
    let mut head = r.take(64 * 1024);
    let _ = head.read_line(&mut line);
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    let mut len = 0usize;
    // Only a browser says where a request comes from: any page may send one.
    let mut from_page = false;
    loop {
        let mut h = String::new();
        if head.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
            from_page |= k.trim().eq_ignore_ascii_case("origin");
        }
    }
    let r = head.into_inner();
    let path = path.trim_end_matches('/');
    if from_page {
        return fail(403, "not for web pages".into());
    }
    match method.as_str() {
        "GET" if matches!(path, "" | "/demo" | "/health") => (200, json!({"ok": true, "service": "btfviewer-demo-api"})),
        "POST" if matches!(path, "" | "/demo") => {
            if len > MAX_BODY {
                return fail(400, "request too large".into());
            }
            let mut body = vec![0; len];
            if r.read_exact(&mut body).is_err() {
                return fail(400, "incomplete request".into());
            }
            let payload = match serde_json::from_slice::<Value>(if body.is_empty() { b"{}" } else { &body }) {
                Ok(v @ Value::Object(_)) => v,
                Ok(_) => return fail(400, "JSON object required".into()),
                Err(e) => return fail(400, format!("invalid JSON: {e}")),
            };
            match link.api(payload) {
                Ok(v) => (200, json!({"ok": true, "result": v})),
                Err(e) => fail(500, e),
            }
        }
        _ => fail(404, "not found".into()),
    }
}

#[cfg(test)]
mod api_tests {
    use super::*;

    #[test]
    fn web_pages_get_no_answer() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut link = Link { tx, run: 0, ctx: egui::Context::default() };
        let mut ask = |head: &str| answer(&mut std::io::Cursor::new(format!("{head}\r\n\r\n{{}}")), &mut link).0;
        assert_eq!(ask("POST /demo HTTP/1.1\r\nOrigin: https://example.com\r\nContent-Length: 2"), 403);
        assert_eq!(ask("POST /demo HTTP/1.1\r\nContent-Length: 2\r\norigin: null"), 403);
        assert_eq!(ask("GET /health HTTP/1.1"), 200);
        assert!(rx.try_recv().is_err(), "nothing reached the app");
    }
}
