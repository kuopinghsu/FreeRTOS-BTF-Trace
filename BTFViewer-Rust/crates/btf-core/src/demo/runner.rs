//! `InAppDemoRunner`: plays a demo script step by step.
//!
//! The runner lives on its own thread, as in Python. It asks a [`Host`] (the
//! window) to do things and waits for each one; [`Control`] is what the
//! window uses to pause, skip, change the voice or stop.
use super::audio::Audio;
use super::*;
use serde_json::{json, Map};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// `<wait ai="true">` never waits longer than this.
const AI_WAIT_CAP: f64 = 4.0;
/// Tags with nothing to do inside the window (`SKIP_TAGS`).
const SKIP_TAGS: [&str; 7] = ["hotkey", "focus", "voice", "note", "comment", "log", "title"];

/// What the runner asks the window to do. Every call returns when it is done.
pub trait Host {
    /// `MainWindow._demo_handle({"op": …})`
    fn api(&mut self, payload: Value) -> Result<Value, String>;
    /// Centre of a named widget, relative to the window.
    fn target(&mut self, name: &str) -> Result<(i64, i64), String>;
    fn window(&mut self) -> (f64, f64);
    /// Moves the demo pointer; `go_on` turns false when the wait must end.
    fn move_pointer(&mut self, x: i64, y: i64, seconds: f64, go_on: &mut dyn FnMut() -> bool);
    fn click(&mut self, x: i64, y: i64);
    fn toast(&mut self, text: &str, error: bool);
    fn press_escape(&mut self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    Stopped,
    Failed(String),
}

#[derive(Debug, PartialEq)]
enum Stop {
    Aborted,
    Skip,
    Failed(String),
}

type Run<T = ()> = Result<T, Stop>;

/// What the status bar of the demo shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub status: String,
    pub can_prev: bool,
    pub can_next: bool,
    pub paused: bool,
    pub lang: String,
    pub outcome: Option<Outcome>,
}

#[derive(Default)]
struct State {
    abort: bool,
    skip: i8,
    restart: bool,
    shown: Shown,
}

impl State {
    fn interrupted(&self) -> bool {
        self.abort || self.skip != 0 || self.restart
    }
}

pub struct Control {
    state: Mutex<State>,
    changed: Condvar,
    audio: Mutex<Box<dyn Audio>>,
    pub languages: Languages,
    /// Tells the window that [`Shown`] changed.
    wake: Box<dyn Fn() + Send + Sync>,
    /// 1.0 plays in real time; tests use 0 to skip the waits.
    pub time_scale: f64,
}

impl Control {
    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn audio(&self) -> MutexGuard<'_, Box<dyn Audio>> {
        self.audio.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.st());
        self.changed.notify_all();
        (self.wake)();
    }

    pub fn shown(&self) -> Shown {
        self.st().shown.clone()
    }

    /// `stop()`
    pub fn stop(&self) {
        self.update(|s| {
            s.abort = true;
            s.shown.paused = false;
        });
        self.audio().stop();
    }

    pub fn skip_prev(&self) {
        self.request_skip(-1);
    }

    pub fn skip_next(&self) {
        self.request_skip(1);
    }

    fn request_skip(&self, dir: i8) {
        if self.st().abort {
            return;
        }
        // The flag first: a stopped clip must not look like a finished one.
        self.update(|s| {
            s.restart = false;
            s.skip = dir;
            s.shown.paused = false;
        });
        self.audio().stop();
    }

    /// `set_voice_lang`: plays the current step again in another language.
    pub fn set_voice_lang(&self, lang: &str) -> String {
        let next = pick_voice_lang(lang, &self.languages.ids(), &self.languages.default_id);
        if self.st().shown.lang != next {
            self.update(|s| {
                s.shown.lang = next.clone();
                s.restart = true;
                s.skip = 0;
                s.shown.paused = false;
            });
            self.audio().stop();
        }
        next
    }

    pub fn toggle_pause(&self) {
        let on = {
            let mut s = self.st();
            if s.abort {
                return;
            }
            s.shown.paused = !s.shown.paused;
            s.shown.paused
        };
        self.changed.notify_all();
        (self.wake)();
        if on {
            self.audio().pause();
        } else {
            self.audio().resume();
        }
    }

    /// `_check`
    fn check(&self) -> Run {
        let s = self.st();
        match (s.abort, s.restart || s.skip != 0) {
            (true, _) => Err(Stop::Aborted),
            (_, true) => Err(Stop::Skip),
            _ => Ok(()),
        }
    }

    fn wait_while_paused(&self) {
        let s = self.st();
        drop(self.changed.wait_while(s, |s| s.shown.paused && !s.interrupted()));
    }

    /// `_wait_interruptible`
    fn wait(&self, seconds: f64) -> Run {
        // A NaN counts as no wait, "inf" as one that only a skip ends.
        let mut left = (seconds * self.time_scale).clamp(0.0, 1e9);
        loop {
            self.wait_while_paused();
            self.check()?;
            if left.is_nan() || left <= 0.0 {
                return Ok(());
            }
            let t0 = Instant::now();
            let s = self.st();
            if !s.interrupted() && !s.shown.paused {
                drop(self.changed.wait_timeout(s, Duration::from_secs_f64(left)));
            }
            left -= t0.elapsed().as_secs_f64();
        }
    }

    /// `_wait_audio`
    fn wait_audio(&self) -> Run {
        while !self.audio().finished() {
            self.check()?;
            let s = self.st();
            if !s.interrupted() {
                drop(self.changed.wait_timeout(s, Duration::from_millis(30)));
            }
        }
        self.check()
    }
}

pub struct Runner<H: Host> {
    host: H,
    ctl: Arc<Control>,
    xml: PathBuf,
    root: Elem,
    vars: Vars,
    defaults: Defaults,
    targets: Vec<(String, (f64, f64))>,
    macros: Vec<(String, Elem)>,
    depth: u32,
    /// The variables of an attribute were too long: the demo ends.
    too_long: std::cell::Cell<bool>,
}

impl<H: Host> Runner<H> {
    pub fn new(host: H, xml: &Path, voice_lang: &str, audio: Box<dyn Audio>, wake: Box<dyn Fn() + Send + Sync>, time_scale: f64) -> Result<Self, String> {
        let root = load_xml(xml)?;
        let mut vars = build_variables(&root, xml)?;
        let languages = merge_voice_langs(&parse_languages(&root), &discover_voice_langs(parent(xml), "en"));
        let lang = pick_voice_lang(voice_lang, &languages.ids(), &languages.default_id);
        vars.insert("VOICE_DEFAULT".into(), languages.default_id.clone());
        let shown = Shown { lang, ..Default::default() };
        Ok(Runner {
            host,
            defaults: parse_defaults(&root)?,
            targets: parse_targets(&root)?,
            macros: parse_macros(&root),
            vars,
            root,
            xml: xml.to_path_buf(),
            ctl: Arc::new(Control {
                state: Mutex::new(State { shown, ..Default::default() }),
                changed: Condvar::new(),
                audio: Mutex::new(audio),
                languages,
                wake,
                time_scale,
            }),
            depth: 0,
            too_long: Default::default(),
        })
    }

    pub fn control(&self) -> Arc<Control> {
        self.ctl.clone()
    }

    /// `run()`, with the outcome stored for the window as well.
    pub fn run(&mut self) -> Outcome {
        let out = match self.steps() {
            Ok(()) => Outcome::Finished,
            Err(Stop::Failed(e)) => Outcome::Failed(e),
            Err(_) => Outcome::Stopped,
        };
        self.ctl.audio().stop();
        self.ctl.update(|s| {
            s.shown.status.clear();
            (s.shown.can_prev, s.shown.can_next) = (false, false);
            s.shown.outcome = Some(out.clone());
        });
        out
    }

    fn steps(&mut self) -> Run {
        let steps = parse_steps(&self.root);
        let total = steps.len();
        let mut i = 0usize;
        while i < total {
            let step = &steps[i];
            {
                let mut s = self.ctl.st();
                if s.abort {
                    return Err(Stop::Aborted);
                }
                (s.skip, s.restart) = (0, false);
            }
            let title = if step.title.is_empty() { &step.id } else { &step.title };
            self.ctl.update(|s| {
                s.shown.status = format!("Demo: {}/{total} — {title}", i + 1);
                (s.shown.can_prev, s.shown.can_next) = (i > 0, i + 1 < total);
            });
            match self.step(&step.el) {
                Ok(()) => i += 1,
                Err(Stop::Skip) => {
                    self.call(json!({"op": "clear_message", "animate": false}), 0.0)?;
                    let s = self.ctl.st();
                    i = match (s.restart, s.skip) {
                        (true, _) => i,
                        (_, d) if d < 0 => i.saturating_sub(1),
                        _ => i + 1,
                    };
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn step(&mut self, el: &Elem) -> Run {
        for child in el.children() {
            self.action(child)?;
            self.check_vars()?;
        }
        self.ctl.wait_audio()?;
        self.ctl.wait(self.defaults.pause)
    }

    fn failed(&self, e: String) -> Stop {
        if self.ctl.st().abort { Stop::Aborted } else { Stop::Failed(e) }
    }

    /// `_api(payload, settle)`
    fn api(&mut self, payload: Value, settle: f64) -> Run<Value> {
        self.check_vars()?;
        let out = self.host.api(payload).map_err(|e| self.failed(e))?;
        if settle > 0.0 {
            self.ctl.wait(settle)?;
        }
        Ok(out)
    }

    fn call(&mut self, payload: Value, settle: f64) -> Run {
        self.api(payload, settle).map(drop)
    }

    fn op(&mut self, op: &str, settle: f64) -> Run {
        self.call(json!({"op": op}), settle)
    }

    /// Nothing when the variables are too long; `check_vars` then ends the demo.
    fn expand(&self, s: &str) -> String {
        expand_vars(s, &self.vars).unwrap_or_else(|_| {
            self.too_long.set(true);
            String::new()
        })
    }

    fn check_vars(&self) -> Run {
        if self.too_long.get() { Err(self.failed(VARS_TOO_LONG.into())) } else { Ok(()) }
    }

    /// `_attr(el, name)`: the first of `names` that is present, expanded.
    fn attr(&self, el: &Elem, names: &[&str], fallback: &str) -> String {
        names.iter().find_map(|n| el.get(n)).map_or_else(|| fallback.to_string(), |v| self.expand(v))
    }

    /// Copies the attributes that are present into the payload.
    fn copy(&self, el: &Elem, keys: &[&str], into: &mut Map<String, Value>) {
        for k in keys {
            if let Some(v) = el.get(k) {
                into.insert(k.to_string(), self.expand(v).into());
            }
        }
    }

    fn number(&self, el: &Elem, name: &str, default: f64) -> Run<f64> {
        el.get(name).map_or(Ok(default), |s| float(s).ok_or_else(|| Stop::Failed(float_err(s))))
    }

    /// `_resolve_xy`
    fn resolve_xy(&mut self, el: &Elem) -> Option<(i64, i64)> {
        let name = strip(&self.attr(el, &["target"], "")).to_string();
        let (fx, fy) = if name.is_empty() {
            (float(&self.attr(el, &["x"], "0.5"))?, float(&self.attr(el, &["y"], "0.5"))?)
        } else if let Ok(p) = self.host.target(&name) {
            return Some(p);
        } else {
            self.targets.iter().rev().find(|t| t.0 == name)?.1
        };
        let (w, h) = self.host.window();
        let at = |f: f64, size: f64| (if f.abs() > 1.0 { f } else { f * size }).round_ties_even() as i64;
        Some((at(fx, w), at(fy, h)))
    }

    fn move_pointer(&mut self, x: i64, y: i64, seconds: f64) -> Run {
        let ctl = self.ctl.clone();
        self.host.move_pointer(x, y, seconds * ctl.time_scale, &mut || ctl.check().is_ok());
        self.ctl.check()
    }

    /// `_run_macro`
    fn run_macro(&mut self, name: &str, call: &Elem) -> Run {
        match name {
            "fit" => return self.op("zoom_view", 0.4),
            "clear_cursors" | "clear_bookmarks" | "clear_annotations" => return self.op(name, 0.0),
            "settings" => return self.call(json!({"op": "settings", "page": "appearance"}), 0.5),
            _ => {}
        }
        let Some(body) = self.macros.iter().find(|m| m.0 == name).map(|m| m.1.clone()) else { return Ok(()) };
        if self.depth >= 100 {
            return Err(Stop::Failed("maximum recursion depth exceeded".into()));
        }
        let saved = self.vars.clone();
        for (k, v) in &call.attrs {
            if k != "ref" && k != "name" {
                self.vars.insert(k.clone(), expand_vars(v, &saved).map_err(Stop::Failed)?);
            }
        }
        for p in call.children().filter(|e| e.tag == "param") {
            if let Some(n) = p.get("name").filter(|n| !n.is_empty()) {
                self.vars.insert(n.to_string(), expand_vars(&p.text_or_value(), &saved).map_err(Stop::Failed)?);
            }
        }
        self.depth += 1;
        let out = body.children().try_for_each(|c| self.action(c));
        self.depth -= 1;
        self.vars = saved;
        out
    }

    /// The narration file for a script path, in the chosen language.
    fn audio_path(&self, rel: &str, lang: &str) -> Option<PathBuf> {
        let def = &self.ctl.languages.default_id;
        let folders = voice_lang_folders(parent(&self.xml));
        let own = voice_path_candidates(rel, lang, def, &folders).into_iter().map(|c| parent(&self.xml).join(self.expand(&c))).find(|p| p.is_file());
        own.or_else(|| {
            let mut vars = self.vars.clone();
            vars.insert("LANG".into(), lang.to_string());
            Some(resolve_media_path(rel, &vars)).filter(|p| p.is_file())
        })
    }

    fn play(&mut self, el: &Elem) -> Run {
        let lang = self.ctl.shown().lang;
        let rel = self.attr(el, &["file"], "");
        let block = truthy(el.get("block"), self.defaults.audio_block);
        let Some(path) = self.audio_path(&rel, &lang) else {
            self.host.toast(&format!("Demo audio missing: {rel}"), true);
            return Ok(());
        };
        let started = self.ctl.audio().start(&path);
        // A stop, skip or pause that came while the player was starting.
        if self.ctl.check().is_err() {
            self.ctl.audio().stop();
        } else if self.ctl.shown().paused {
            self.ctl.audio().pause();
        }
        match started {
            Err(e) => {
                self.host.toast(&e, true);
                Ok(())
            }
            Ok(()) if block => self.ctl.wait_audio(),
            Ok(()) => Ok(()),
        }
    }

    fn show_message(&mut self, el: &Elem) -> Run {
        let text = strip(&self.expand(&self.attr(el, &["text", "message"], &el.text()))).to_string();
        let sec = float(&self.attr(el, &["seconds", "duration"], "2")).unwrap_or(2.0);
        let shown = self.call(json!({"op": "show_message", "text": text}), 0.0).and_then(|_| self.ctl.wait(sec.max(0.0)));
        if !text.is_empty() {
            let animate = shown != Err(Stop::Skip);
            let cleared = self.call(json!({"op": "clear_message", "animate": animate}), 0.0);
            shown.and(cleared)
        } else {
            shown
        }
    }

    /// Human-paced typing into a named field.
    fn type_text(&mut self, el: &Elem) -> Run {
        let target = strip(&self.attr(el, &["target"], "")).to_string();
        let text = self.attr(el, &["text"], &el.text());
        let delay = float(&self.attr(el, &["delay"], "0.1")).unwrap_or(0.1);
        if text.is_empty() {
            return Ok(());
        }
        if !target.is_empty() {
            self.call(json!({"op": "focus_widget", "target": target}), 0.0)?;
        }
        let mut typed = String::new();
        for ch in text.chars() {
            self.ctl.check()?;
            typed.push(ch);
            self.call(json!({"op": "set_text", "target": target, "text": typed}), 0.0)?;
            if delay != 0.0 {
                self.ctl.wait(delay)?;
            }
        }
        Ok(())
    }

    fn sweep(&mut self, el: &Elem) -> Run {
        let (w, h) = self.host.window();
        let (yf, x0, x1) = (self.number(el, "y", 0.055)?, self.number(el, "x0", 0.1)?, self.number(el, "x1", 0.85)?);
        let steps = el.get("steps").map_or(Ok(8), |s| strip(s).parse::<i64>().map_err(|_| Stop::Failed(format!("invalid literal for int() with base 10: {}", crate::compare::pyfmt::str_repr(s)))))?.max(1);
        let pause = self.number(el, "pause", 0.3)?;
        for i in 0..steps {
            self.ctl.check()?;
            let fx = x0 + (x1 - x0) * (i as f64 / (steps - 1).max(1) as f64);
            self.move_pointer((fx * w) as i64, (yf * h) as i64, 0.2)?;
            self.ctl.wait(pause)?;
        }
        Ok(())
    }

    /// `_run_action`
    fn action(&mut self, el: &Elem) -> Run {
        self.ctl.wait_while_paused();
        self.ctl.check()?;
        let tag = el.tag.as_str();
        if SKIP_TAGS.contains(&tag) {
            if tag == "hotkey" && matches!(self.attr(el, &["keys"], "").to_lowercase().as_str(), "esc" | "escape") {
                self.host.press_escape();
            }
            return Ok(());
        }
        // `{"op": op}` plus the attributes that are present.
        let with = |me: &Self, op: &str, keys: &[&str]| {
            let mut m = Map::new();
            m.insert("op".into(), op.into());
            me.copy(el, keys, &mut m);
            m
        };
        let closes = el.get("close").is_some();
        match tag {
            "move" | "click" => {
                if let Some((x, y)) = self.resolve_xy(el) {
                    let sec = self.number(el, "duration", self.defaults.move_duration)?;
                    self.move_pointer(x, y, sec)?;
                    if tag == "click" {
                        self.host.click(x, y);
                    }
                }
                Ok(())
            }
            "sweep" => self.sweep(el),
            "press" => {
                match self.attr(el, &["key"], "").to_lowercase().as_str() {
                    "esc" | "escape" => self.host.press_escape(),
                    "enter" | "return" => {
                        let target = strip(&self.attr(el, &["target"], "")).to_string();
                        return self.call(json!({"op": "press_enter", "target": target}), 0.4);
                    }
                    _ => {}
                }
                Ok(())
            }
            "type" => self.type_text(el),
            "confirm" => {
                let prompt = self.expand(&el.get("prompt").filter(|p| !p.is_empty()).map_or_else(|| el.text(), String::from));
                if !prompt.is_empty() {
                    self.host.toast(&prompt, false);
                }
                Ok(())
            }
            "show_message" | "message" | "show_msg" => self.show_message(el),
            "audio" | "play" => self.play(el),
            "wait_audio" => self.ctl.wait_audio(),
            "stop_audio" => {
                self.ctl.audio().stop();
                Ok(())
            }
            "wait" => {
                let sec = if truthy(el.get("ai"), false) {
                    self.number(el, "seconds", self.defaults.ai_wait)?.min(AI_WAIT_CAP)
                } else {
                    self.number(el, "seconds", 1.0)?
                };
                self.ctl.wait(sec)
            }
            "macro" => {
                let name = self.attr(el, &["ref", "name"], "");
                self.run_macro(&name, el)
            }
            "highlight" => {
                let task = self.attr(el, &["task", "name"], "");
                self.call(json!({"op": "highlight", "task": task}), 0.0)
            }
            "clear_highlight" | "clear_cursors" | "clear_bookmarks" | "clear_annotations" => self.op(tag, 0.0),
            "tab_nav" => {
                let dir = strip(&self.attr(el, &["dir", "direction"], "next")).to_lowercase();
                let forward = !matches!(dir.as_str(), "prev" | "previous" | "back" | "shift" | "shift+tab");
                self.call(json!({"op": "tab_nav", "forward": forward}), 0.4)
            }
            "cursors" => {
                let mut m = with(self, "cursors", &["unit", "limit", "zoom"]);
                m.insert("times".into(), self.attr(el, &["times", "timestamps"], "").into());
                self.call(m.into(), 0.15)
            }
            "zoom_range" => {
                let mut m = with(self, tag, &["unit"]);
                let start = self.attr(el, &["start"], "");
                if start.is_empty() && el.get("times").is_some_and(|t| !t.is_empty()) {
                    m.insert("times".into(), self.attr(el, &["times"], "").into());
                } else {
                    m.insert("start".into(), start.into());
                    m.insert("end".into(), self.attr(el, &["end"], "").into());
                }
                self.call(m.into(), 0.6)
            }
            "zoom_view" | "full_view" | "zoom_full" => self.op("zoom_view", 0.4),
            "fit_view" | "fit_api" => self.op("fit", 0.4),
            "zoom_1to1" | "one_to_one" | "1to1" => self.op("zoom_1to1", 0.4),
            "zoom_in" => {
                let s = self.attr(el, &["times"], "1");
                let times = float(&s).ok_or_else(|| Stop::Failed(float_err(&s)))? as i64;
                for _ in 0..times.max(1) {
                    self.ctl.check()?;
                    self.op("zoom_in", 0.4)?;
                }
                Ok(())
            }
            "zoom_out" => self.op("zoom_out", 0.4),
            "limit" => {
                let on = self.attr(el, &["on", "enabled"], "true");
                self.call(json!({"op": "limit", "on": on}), 0.0)
            }
            "stats_section" => {
                let mut m = with(self, tag, &["expand", "collapse_others", "scroll"]);
                m.insert("id".into(), self.attr(el, &["id", "section"], "").into());
                let folds = m.get("expand").and_then(Value::as_str).is_some_and(|e| matches!(e.to_lowercase().as_str(), "0" | "false" | "no" | "off"));
                self.call(m.into(), if folds { 0.35 } else { 0.55 })
            }
            "stats_reset" | "stats_done" => self.call(json!({"op": "stats_section", "id": "", "expand": "false", "collapse_others": "true", "scroll": "top"}), 0.4),
            "jump_wcet" => {
                let task = self.attr(el, &["task", "name"], "");
                self.call(json!({"op": "jump_wcet", "task": task}), 0.7)
            }
            "move_view" | "move_viewport" | "pan_view" => {
                let mut m = with(self, "move_view", &["unit"]);
                m.insert("task".into(), self.attr(el, &["task", "name"], "").into());
                let key = ["time", "ns", "at"].into_iter().find(|k| el.get(k).is_some());
                m.insert("time_omitted".into(), key.is_none().into());
                if let Some(k) = key {
                    m.insert("time".into(), self.attr(el, &[k], "").into());
                }
                self.call(m.into(), 0.4)
            }
            "panel" => {
                let name = self.attr(el, &["name", "tab"], "stats");
                self.call(json!({"op": "panel", "name": name}), 0.0)
            }
            "view_mode" | "view" => {
                let mode = self.attr(el, &["mode", "name"], "task");
                self.call(json!({"op": "view_mode", "mode": mode}), 0.45)
            }
            "cpu_load" | "load" => {
                let on = self.attr(el, &["on", "enabled"], "true");
                self.call(json!({"op": "cpu_load", "on": on}), 0.4)
            }
            "analysis" => self.call(with(self, tag, &["open", "close", "action"]).into(), if closes { 0.45 } else { 0.7 }),
            "notebook" | "investigation_notebook" => self.call(with(self, "notebook", &["open", "close", "action", "scaffold"]).into(), if closes { 0.45 } else { 0.8 }),
            "heatmap" | "chord" | "corridor" => {
                let op = if tag == "chord" { "chord" } else { "heatmap" };
                self.call(with(self, op, &["mode", "open", "close", "action"]).into(), if closes { 0.45 } else { 0.7 })
            }
            "tick_dist" | "tick_distribution" => self.call(with(self, "tick_dist", &["close", "action"]).into(), 0.4),
            "find" => {
                let mut m = with(self, tag, &["query", "text", "q", "clear", "next"]);
                if !["query", "text", "q", "clear"].iter().any(|k| m.contains_key(*k)) {
                    m.insert("query".into(), self.expand(&el.text()).into());
                }
                self.call(m.into(), 0.45)
            }
            "settings" => {
                let mut m = with(self, tag, &["page", "name", "open", "close", "action"]);
                if !["page", "name", "close"].iter().any(|k| m.contains_key(*k)) {
                    m.insert("page".into(), "Appearance".into());
                }
                self.call(m.into(), if closes { 0.4 } else { 0.5 })
            }
            "ui" | "command" | "demo_api" => {
                let mut m = Map::new();
                for (k, v) in &el.attrs {
                    m.insert(k.clone(), self.expand(v).into());
                }
                // <ui op="…"/> replaces the op, as in Python.
                m.entry("op").or_insert_with(|| if tag == "demo_api" { "".into() } else { "ui".into() });
                self.call(m.into(), 0.0)
            }
            // <scroll/> and unknown tags do nothing.
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Logs what it is asked; `fail` names an op that errors.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<String>>>);

    impl Log {
        fn add(&self, s: String) {
            self.0.lock().unwrap().push(s);
        }
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }

    struct MockHost {
        log: Log,
        ctl: Arc<Mutex<Option<Arc<Control>>>>,
    }

    impl Host for MockHost {
        fn api(&mut self, p: Value) -> Result<Value, String> {
            self.log.add(p.to_string());
            let ctl = self.ctl.lock().unwrap().clone();
            // Scripted interruptions: <highlight task="!next"/> and friends.
            match (p["task"].as_str().unwrap_or(""), ctl) {
                ("!fail", _) => return Err("unknown task".into()),
                ("!next", Some(c)) => c.skip_next(),
                ("!prev", Some(c)) => c.skip_prev(),
                ("!stop", Some(c)) => c.stop(),
                ("!zh", Some(c)) => {
                    c.set_voice_lang("zh_TW");
                }
                _ => {}
            }
            Ok(Value::Null)
        }
        fn target(&mut self, name: &str) -> Result<(i64, i64), String> {
            if name == "live" { Ok((7, 9)) } else { Err("unknown target".into()) }
        }
        fn window(&mut self) -> (f64, f64) {
            (1000.0, 500.0)
        }
        fn move_pointer(&mut self, x: i64, y: i64, s: f64, _: &mut dyn FnMut() -> bool) {
            self.log.add(format!("move {x},{y} {s}"));
        }
        fn click(&mut self, x: i64, y: i64) {
            self.log.add(format!("click {x},{y}"));
        }
        fn toast(&mut self, t: &str, e: bool) {
            self.log.add(format!("toast {e} {t}"));
        }
        fn press_escape(&mut self) {
            self.log.add("esc".into());
        }
    }

    struct MockAudio(Log, bool);

    impl Audio for MockAudio {
        fn start(&mut self, p: &Path) -> Result<(), String> {
            let tail: Vec<_> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            self.0.add(format!("play {}/{}", tail[1], tail[0]));
            self.1 = true;
            Ok(())
        }
        fn stop(&mut self) {
            if std::mem::take(&mut self.1) {
                self.0.add("cut".into());
            }
        }
        fn pause(&mut self) {}
        fn resume(&mut self) {}
        fn finished(&mut self) -> bool {
            self.1 = false;
            true
        }
    }

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn play(name: &str, steps: &str, lang: &str) -> (Outcome, Vec<String>) {
        let dir = Dir(std::env::temp_dir().join(format!("btf-demo-{name}-{}", std::process::id())));
        for f in ["voice/en/a.mp3", "voice/zh-tw/a.mp3", "voice/b.wav"] {
            let p = dir.0.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        let xml = dir.0.join("demo.xml");
        let text = format!(
            r#"<demo><meta><who>CS[27]</who><languages default="en"><language id="en"/><language id="zh-tw"/></languages></meta>
            <defaults pause="0"/><targets><point name="spot" x="0.5" y="0.25"/><point name="px" x="30" y="40"/></targets>
            <macros><macro name="hi"><highlight task="${{t}}/${{who}}"/></macro><macro name="loop"><macro ref="loop"/></macro></macros>
            <steps>{steps}</steps></demo>"#
        );
        std::fs::write(&xml, text).unwrap();
        let log = Log::default();
        let ctl = Arc::new(Mutex::new(None));
        let host = MockHost { log: log.clone(), ctl: ctl.clone() };
        let mut r = Runner::new(host, &xml, lang, Box::new(MockAudio(log.clone(), false)), Box::new(|| {}), 0.0).unwrap();
        *ctl.lock().unwrap() = Some(r.control());
        let out = r.run();
        assert_eq!(r.control().shown().outcome.as_ref(), Some(&out));
        assert_eq!(r.control().shown().status, "");
        (out, log.take())
    }

    #[test]
    fn tags_become_window_operations() {
        let (out, log) = play(
            "tags",
            r#"<step><focus/><hotkey keys="esc"/><hotkey keys="mod+0"/>
            <move target="live"/><move target="spot" duration="3"/><click target="px"/><move target="gone"/><move x="0.1" y="1.0"/>
            <macro ref="fit"/><macro ref="hi" t="A"/><macro ref="hi"><param name="t">B</param></macro>
            <cursors times="1,2" unit="s" limit="true"/><zoom_in times="2"/><tab_nav dir="prev"/>
            <stats_section id="cores" scroll="top"/><stats_reset/><move_view task="X"/><move_view time="0" unit="s"/>
            <show_message text="${who}" seconds="5"/><find>${who}</find><settings page="AI"/><settings close="true"/>
            <type target="stats_find" text="ab"/><press key="enter" target="stats_find"/>
            <confirm prompt="Look"/><audio file="${XML_DIR}/voice/a.mp3"/><audio file="voice/b.aac"/><audio file="voice/none.mp3"/>
            <ui action="fit"/><demo_api op="ping"/><unknown/><scroll/></step>"#,
            "zh_TW",
        );
        assert_eq!(out, Outcome::Finished);
        let want = [
            "esc",
            "move 7,9 0",
            "move 500,125 0",
            "move 30,40 0",
            "click 30,40",
            "move 100,500 0",
            r#"{"op":"zoom_view"}"#,
            r#"{"op":"highlight","task":"A/CS[27]"}"#,
            r#"{"op":"highlight","task":"B/CS[27]"}"#,
            r#"{"op":"cursors","unit":"s","limit":"true","times":"1,2"}"#,
            r#"{"op":"zoom_in"}"#,
            r#"{"op":"zoom_in"}"#,
            r#"{"op":"tab_nav","forward":false}"#,
            r#"{"op":"stats_section","scroll":"top","id":"cores"}"#,
            r#"{"op":"stats_section","id":"","expand":"false","collapse_others":"true","scroll":"top"}"#,
            r#"{"op":"move_view","task":"X","time_omitted":true}"#,
            r#"{"op":"move_view","unit":"s","task":"","time_omitted":false,"time":"0"}"#,
            r#"{"op":"show_message","text":"CS[27]"}"#,
            r#"{"op":"clear_message","animate":true}"#,
            r#"{"op":"find","query":"CS[27]"}"#,
            r#"{"op":"settings","page":"AI"}"#,
            r#"{"op":"settings","close":"true"}"#,
            r#"{"op":"focus_widget","target":"stats_find"}"#,
            r#"{"op":"set_text","target":"stats_find","text":"a"}"#,
            r#"{"op":"set_text","target":"stats_find","text":"ab"}"#,
            r#"{"op":"press_enter","target":"stats_find"}"#,
            "toast false Look",
            "play zh-tw/a.mp3",
            "play voice/b.wav",
            "toast true Demo audio missing: voice/none.mp3",
            r#"{"op":"ui","action":"fit"}"#,
            r#"{"op":"ping"}"#,
        ];
        let got: Vec<String> = log.iter().filter(|l| *l != "cut").map(|l| l.replace(r#""action":"fit","op":"ui""#, r#""op":"ui","action":"fit""#)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn skipping_stopping_and_errors() {
        let steps = |t: &str| format!(r#"<step title="1"><highlight task="{t}"/><highlight task="one"/></step><step title="2"><highlight task="two"/></step>"#);
        let tasks = |log: Vec<String>| log.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()?["task"].as_str().map(String::from)).collect::<Vec<_>>();
        let (out, log) = play("next", &steps("!next"), "");
        assert_eq!((out, tasks(log)), (Outcome::Finished, vec!["!next".into(), "two".into()]));
        let (out, log) = play("stop", &steps("!stop"), "");
        assert_eq!((out, tasks(log)), (Outcome::Stopped, vec!["!stop".into()]));
        let (out, log) = play("fail", &steps("!fail"), "");
        assert_eq!((out, tasks(log)), (Outcome::Failed("unknown task".into()), vec!["!fail".into()]));
        assert!(matches!(play("loop", r#"<step><macro ref="loop"/></step>"#, "").0, Outcome::Failed(e) if e.contains("recursion")));
        // A new voice plays the step again; the second time it is already chosen.
        let (_, log) = play("voice", r#"<step><audio file="voice/a.mp3"/><highlight task="!zh"/><wait/></step>"#, "en");
        let played: Vec<&String> = log.iter().filter(|l| l.starts_with("play")).collect();
        assert_eq!(played, ["play en/a.mp3", "play zh-tw/a.mp3"]);
    }

    #[test]
    fn going_back_replays_the_previous_step() {
        // Step 2 goes back once; the second time round it must not again.
        let log = Log::default();
        let ctl: Arc<Mutex<Option<Arc<Control>>>> = Default::default();
        struct Once(MockHost, bool);
        impl Host for Once {
            fn api(&mut self, mut p: Value) -> Result<Value, String> {
                if p["task"] == "!prev" && std::mem::replace(&mut self.1, true) {
                    p["task"] = "end".into();
                }
                self.0.api(p)
            }
            fn target(&mut self, n: &str) -> Result<(i64, i64), String> {
                self.0.target(n)
            }
            fn window(&mut self) -> (f64, f64) {
                self.0.window()
            }
            fn move_pointer(&mut self, _: i64, _: i64, _: f64, _: &mut dyn FnMut() -> bool) {}
            fn click(&mut self, _: i64, _: i64) {}
            fn toast(&mut self, _: &str, _: bool) {}
            fn press_escape(&mut self) {}
        }
        let dir = Dir(std::env::temp_dir().join(format!("btf-demo-prev-{}", std::process::id())));
        std::fs::create_dir_all(&dir.0).unwrap();
        let xml = dir.0.join("d.xml");
        std::fs::write(&xml, r#"<demo><steps><step><highlight task="a"/></step><step><highlight task="!prev"/><highlight task="b"/></step></steps></demo>"#).unwrap();
        let host = Once(MockHost { log: log.clone(), ctl: ctl.clone() }, false);
        let mut r = Runner::new(host, &xml, "", Box::new(MockAudio(log.clone(), false)), Box::new(|| {}), 0.0).unwrap();
        *ctl.lock().unwrap() = Some(r.control());
        assert_eq!(r.run(), Outcome::Finished);
        let tasks: Vec<String> = log.take().iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()?["task"].as_str().map(String::from)).collect();
        assert_eq!(tasks, ["a", "!prev", "a", "end", "b"]);
    }

    #[test]
    fn a_step_with_too_long_variables_ends_the_demo() {
        let task = "${who}".repeat(11_000);
        let (out, log) = play("long", &format!(r#"<step><highlight task="{task}"/><highlight task="after"/></step>"#), "");
        assert_eq!(out, Outcome::Failed(VARS_TOO_LONG.into()));
        assert!(!log.iter().any(|l| l.contains("highlight")), "{log:?}");
    }

    #[test]
    fn pausing_holds_the_waits() {
        let log = Log::default();
        let audio = Box::new(MockAudio(log, false));
        let ctl = Arc::new(Control {
            state: Default::default(),
            changed: Condvar::new(),
            audio: Mutex::new(audio),
            languages: parse_languages(&Elem::default()),
            wake: Box::new(|| {}),
            time_scale: 1.0,
        });
        ctl.toggle_pause();
        let (c, t0) = (ctl.clone(), Instant::now());
        let t = std::thread::spawn(move || (c.wait(0.05), t0.elapsed()));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!t.is_finished(), "a paused wait must not end");
        ctl.toggle_pause();
        let (out, took) = t.join().unwrap();
        assert_eq!(out, Ok(()));
        assert!(took >= Duration::from_millis(190), "the wait starts over from where it was: {took:?}");
        // Skipping ends a long wait at once, and resumes a paused demo.
        ctl.toggle_pause();
        let c = ctl.clone();
        let t = std::thread::spawn(move || c.wait(600.0));
        std::thread::sleep(Duration::from_millis(20));
        ctl.skip_next();
        assert_eq!(t.join().unwrap(), Err(Stop::Skip));
        assert!(!ctl.shown().paused);
    }
}
