//! `perfetto_export.py`: Chrome Trace Event JSON for https://ui.perfetto.dev.
//!
//! The JSON is written straight to text (a trace gives two events per slice),
//! byte-identical to Python's `json.dump`.
use super::anonymize::AliasMap;
use crate::ai::pyjson::{float_repr, write_str};
use crate::names::{is_tag_sti_channel, task_display_name, task_merge_key, STI_EXPANDABLE_RE};
use crate::timefmt::to_ns;
use crate::BtfTrace;
use indexmap::IndexMap;
use std::collections::{BTreeMap, HashMap};

const PID_CORES: i64 = 1;
const PID_TASKS: i64 = 2;
const PID_STI: i64 = 3;
const PID_INTERVALS: i64 = 4;
const PID_TAGS: i64 = 5;
const PID_SYNC: i64 = 6;

type Window = Option<(i64, i64)>;

/// `_tag_label`
fn tag_label(channel: &str) -> String {
    match STI_EXPANDABLE_RE.captures(channel) {
        None => channel.to_string(),
        Some(c) => c.get(1).map_or("Tag".into(), |d| format!("Tag {}", d.as_str())),
    }
}

fn in_range(t: i64, w: Window) -> bool {
    w.is_none_or(|(lo, hi)| lo <= t && t < hi)
}

fn clip(start: i64, end: i64, w: Window) -> Option<(i64, i64)> {
    let (s, e) = w.map_or((start, end), |(lo, hi)| (start.max(lo), end.min(hi)));
    (e > s).then_some((s, e))
}

fn is_sync_target(ch: &str) -> bool {
    matches!(ch, "mutex" | "sem" | "queue")
}

fn skip_sti(ch: &str, skip_sync: bool) -> bool {
    matches!(ch, "interval_start" | "interval_stop") || is_tag_sti_channel(ch) || (skip_sync && is_sync_target(ch))
}

/// JSON text in one of the two styles the export uses: `separators=(",",":"),
/// ensure_ascii=False`, or (after anonymizing) plain `json.dump`.
struct Out<'a> {
    s: String,
    alias: Option<&'a AliasMap>,
    cache: HashMap<String, String>,
}

impl Out<'_> {
    fn sep(&mut self) {
        if !self.s.ends_with(['{', '[']) {
            self.s.push_str(if self.alias.is_some() { ", " } else { "," });
        }
    }
    fn key(&mut self, k: &str) {
        self.sep();
        write_str(&mut self.s, k, self.alias.is_some());
        self.s.push_str(if self.alias.is_some() { ": " } else { ":" });
    }
    fn str(&mut self, k: &str, v: &str) {
        self.key(k);
        match self.alias {
            None => write_str(&mut self.s, v, false),
            Some(_) if super::anonymize::FIXED_JSON_KEYS.contains(&k) => write_str(&mut self.s, v, true),
            Some(m) => {
                if !self.cache.contains_key(v) {
                    self.cache.insert(v.to_string(), m.text(v));
                }
                write_str(&mut self.s, &self.cache[v], true);
            }
        }
    }
    fn raw(&mut self, k: &str, v: &str) {
        self.key(k);
        self.s.push_str(v);
    }
    fn int(&mut self, k: &str, v: i64) {
        self.raw(k, &v.to_string());
    }
    fn num(&mut self, k: &str, v: f64) {
        self.raw(k, &float_repr(v));
    }
    fn open(&mut self, k: &str, c: char) {
        self.key(k);
        self.s.push(c);
    }
    fn close(&mut self, c: char) {
        self.s.push(c);
    }
    /// One event: `head` fields, then `args` when given.
    fn event(&mut self, head: impl FnOnce(&mut Self), args: Option<&dyn Fn(&mut Self)>) {
        self.sep();
        self.s.push('{');
        head(self);
        if let Some(a) = args {
            self.open("args", '{');
            a(self);
            self.close('}');
        }
        self.close('}');
    }
    fn process(&mut self, pid: i64, name: &str) {
        self.event(
            |o| {
                o.str("name", "process_name");
                o.str("ph", "M");
                o.int("pid", pid);
            },
            Some(&|o| o.str("name", name)),
        );
    }
    fn thread(&mut self, pid: i64, tid: i64, name: &str) {
        self.event(
            |o| {
                o.str("name", "thread_name");
                o.str("ph", "M");
                o.int("pid", pid);
                o.int("tid", tid);
            },
            Some(&|o| o.str("name", name)),
        );
    }
    /// `ph: "X"` slice.
    fn slice(&mut self, name: &str, cat: &str, ts: f64, dur: f64, pid: i64, tid: i64, args: &dyn Fn(&mut Self)) {
        self.event(
            |o| {
                o.str("name", name);
                o.str("cat", cat);
                o.str("ph", "X");
                o.num("ts", ts);
                o.num("dur", dur);
                o.int("pid", pid);
                o.int("tid", tid);
            },
            Some(args),
        );
    }
    /// `ph: "i"` thread-scoped instant.
    fn instant(&mut self, name: &str, cat: &str, ts: f64, pid: i64, tid: i64, args: Option<&dyn Fn(&mut Self)>) {
        self.event(
            |o| {
                o.str("name", name);
                o.str("cat", cat);
                o.str("ph", "i");
                o.str("s", "t");
                o.num("ts", ts);
                o.int("pid", pid);
                o.int("tid", tid);
            },
            args,
        );
    }
}

fn write_events(t: &BtfTrace, w: Window, o: &mut Out) {
    let scale = if t.time_scale.is_empty() { "ns" } else { t.time_scale.as_str() };
    let us = |v: i64| to_ns(v as f64, scale) / 1000.0;
    let skip_sync = t.has_sync_object_instrumentation;
    let label_of = |mk: &str, raw: &str| task_display_name(t.task_repr.get(mk).map_or(raw, |s| s.as_str()));

    // Cores / tasks metadata
    o.process(PID_CORES, "Cores");
    let mut core_tid: HashMap<String, i64> = HashMap::new();
    for (i, c) in t.core_names.iter().enumerate() {
        core_tid.insert(c.clone(), i as i64 + 1);
        o.thread(PID_CORES, i as i64 + 1, c);
    }
    o.process(PID_TASKS, "Tasks");
    let mut task_tid: HashMap<String, i64> = HashMap::new();
    for (i, mk) in t.tasks.iter().enumerate() {
        task_tid.insert(mk.clone(), i as i64 + 1);
        o.thread(PID_TASKS, i as i64 + 1, &label_of(mk, mk));
    }

    // Run slices (one pass; discovers missing tracks)
    let mut mk_of: HashMap<&str, (String, String)> = HashMap::new();
    for seg in &t.segments {
        let Some((a, b)) = clip(seg.start, seg.end, w) else {
            continue;
        };
        if !seg.core.is_empty() && !core_tid.contains_key(&*seg.core) {
            let tid = core_tid.len() as i64 + 1;
            core_tid.insert(seg.core.to_string(), tid);
            o.thread(PID_CORES, tid, &seg.core);
        }
        let (mk, label) = mk_of.entry(&seg.task).or_insert_with(|| {
            let mk = task_merge_key(&seg.task);
            let label = label_of(&mk, &seg.task);
            (mk, label)
        });
        let tid = match task_tid.get(mk) {
            Some(&v) => v,
            None => {
                let v = task_tid.len() as i64 + 1;
                task_tid.insert(mk.clone(), v);
                o.thread(PID_TASKS, v, label);
                v
            }
        };
        let (ts, dur) = (us(a), us(b - a).max(0.0));
        let args = |o: &mut Out| {
            o.str("core", &seg.core);
            o.str("task", label);
        };
        if let Some(&ctid) = core_tid.get(&*seg.core) {
            o.slice(label, "sched", ts, dur, PID_CORES, ctid, &args);
        }
        o.slice("run", "sched", ts, dur, PID_TASKS, tid, &args);
    }

    // Migrations as instants on the task track
    for m in t.migrations.iter().filter(|m| in_range(m.ns, w)) {
        let Some(&tid) = task_tid.get(&m.merge_key) else {
            continue;
        };
        o.instant(
            "migrate",
            "sched",
            us(m.ns),
            PID_TASKS,
            tid,
            Some(&|o| {
                o.str("from_core", &m.from_core);
                o.str("to_core", &m.to_core);
                o.int("gap_ns", to_ns(m.gap_ns as f64, &t.time_scale).round() as i64);
            }),
        );
    }

    // STI channels (interval / tag / paired sync channels have their own tracks)
    let channels: Vec<&String> = t.sti_channels.iter().filter(|c| !skip_sti(c, skip_sync)).collect();
    let ticks: Vec<i64> = t.tick_sti_times.iter().copied().filter(|&x| in_range(x, w)).collect();
    let evs: Vec<_> = t.sti_events.iter().filter(|e| !skip_sti(&e.target, skip_sync) && in_range(e.time, w)).collect();
    if !(channels.is_empty() && ticks.is_empty() && evs.is_empty()) {
        o.process(PID_STI, "STI");
    }
    let mut sti_tid: HashMap<&str, i64> = HashMap::new();
    for (i, ch) in channels.iter().enumerate() {
        sti_tid.insert(ch, i as i64 + 1);
        o.thread(PID_STI, i as i64 + 1, ch);
    }
    for e in evs {
        let tid = match sti_tid.get(&*e.target) {
            Some(&v) => v,
            None => {
                let v = sti_tid.len() as i64 + 1;
                sti_tid.insert(&e.target, v);
                o.thread(PID_STI, v, &e.target);
                v
            }
        };
        let name = [&e.note, &e.event, &e.target].into_iter().find(|s| !s.is_empty()).unwrap_or(&e.target);
        o.instant(
            name,
            "sti",
            us(e.time),
            PID_STI,
            tid,
            Some(&|o| {
                o.str("channel", &e.target);
                o.str("event", &e.event);
                o.str("note", &e.note);
                o.str("core", &e.core);
            }),
        );
    }
    if !ticks.is_empty() {
        let tid = sti_tid.len() as i64 + 1;
        o.thread(PID_STI, tid, "TICK");
        for x in ticks {
            o.instant("TICK", "sti", us(x), PID_STI, tid, None);
        }
    }

    // Paired intervals (tracks are listed before the slices)
    let mut id_tid: IndexMap<&str, i64> = IndexMap::new();
    for (i, id) in t.interval_ids.iter().enumerate() {
        id_tid.insert(id, i as i64 + 1);
    }
    let mut hits = Vec::new();
    for inst in &t.interval_instances {
        let Some((a, b)) = clip(inst.start_ns, inst.stop_ns, w) else {
            continue;
        };
        let next = id_tid.len() as i64 + 1;
        hits.push((inst, *id_tid.entry(&inst.id).or_insert(next), a, b));
    }
    if !hits.is_empty() {
        o.process(PID_INTERVALS, "Intervals");
        let mut rows: Vec<_> = id_tid.iter().collect();
        rows.sort_by_key(|r| *r.1);
        for (id, &tid) in rows {
            o.thread(PID_INTERVALS, tid, id);
        }
        for (inst, tid, a, b) in hits {
            o.slice(&inst.id, "interval", us(a), us(b - a).max(0.0), PID_INTERVALS, tid, &|o| {
                o.str("start_core", &inst.start_core);
                o.str("stop_core", &inst.stop_core);
                o.str("task_id", inst.task_id.as_deref().unwrap_or(""));
            });
        }
    }

    // Tag counters
    let tag_hits = || {
        t.tag_channels.iter().enumerate().flat_map(|(i, ch)| {
            t.tag_samples_by_channel.get(ch).into_iter().flatten().map(move |s| (i as i64 + 1, ch, s))
        })
    };
    if tag_hits().any(|(_, _, s)| in_range(s.time_ns, w)) {
        o.process(PID_TAGS, "Tags");
        for (i, ch) in t.tag_channels.iter().enumerate() {
            o.thread(PID_TAGS, i as i64 + 1, &tag_label(ch));
        }
        for (tid, ch, s) in tag_hits().filter(|(_, _, s)| in_range(s.time_ns, w)) {
            o.event(
                |o| {
                    o.str("name", &tag_label(ch));
                    o.str("cat", "tag");
                    o.str("ph", "C");
                    o.num("ts", us(s.time_ns));
                    o.int("pid", PID_TAGS);
                    o.int("tid", tid);
                },
                Some(&|o| {
                    o.num("value", s.value);
                    o.str("channel", ch);
                    o.str("core", &s.core);
                }),
            );
        }
    }

    // Sync object holds (process + tracks precede the events, so buffer them)
    if skip_sync {
        let mut names: BTreeMap<i64, String> = BTreeMap::new();
        let mut tids: HashMap<String, i64> = HashMap::new();
        let mut sub = Out { s: "[".into(), alias: o.alias, cache: std::mem::take(&mut o.cache) };
        for obj in t.sync_objects.values() {
            let kind = if obj.kind.is_empty() { "sync" } else { obj.kind.as_str() };
            let thread = crate::compare::pyfmt::strip(&format!("{kind} {}", obj.ptr)).to_string();
            let key = if obj.key.is_empty() { format!("{kind}:{}", obj.ptr) } else { obj.key.clone() };
            let next = tids.len() as i64 + 1;
            let tid = *tids.entry(key).or_insert(next);
            names.insert(tid, thread.clone());
            for (name, at) in [("create", obj.create_ns), ("delete", obj.delete_ns)] {
                if let Some(at) = at.filter(|&x| in_range(x, w)) {
                    sub.instant(
                        name,
                        "sync",
                        us(at),
                        PID_SYNC,
                        tid,
                        Some(&|o| {
                            o.str("kind", kind);
                            o.str("ptr", &obj.ptr);
                            o.str("object", &thread);
                        }),
                    );
                }
            }
            for h in &obj.holds {
                let Some((a, b)) = clip(h.start_ns, h.stop_ns, w) else {
                    continue;
                };
                let holder = if h.holder_label.is_empty() { "hold" } else { h.holder_label.as_str() };
                sub.slice(holder, "sync", us(a), us(b - a).max(0.0), PID_SYNC, tid, &|o| {
                    o.str("kind", kind);
                    o.str("ptr", &obj.ptr);
                    o.str("object", &thread);
                    o.str("take_core", &h.take_core);
                    o.str("give_core", &h.give_core);
                    o.raw("signal", if h.signal { "true" } else { "false" });
                });
            }
        }
        o.cache = std::mem::take(&mut sub.cache);
        if sub.s.len() > 1 {
            o.process(PID_SYNC, "Sync");
            for (tid, name) in names {
                o.thread(PID_SYNC, tid, &name);
            }
            o.sep();
            o.s.push_str(&sub.s[1..]);
        }
    }
}

/// The file `export_perfetto` writes; with `alias` also the anonymizing
/// rewrite `_run_perfetto_export` does afterwards.
pub fn perfetto_json(t: &BtfTrace, window: Window, alias: Option<&AliasMap>) -> Result<String, String> {
    if window.is_some_and(|(lo, hi)| hi <= lo) {
        return Err("hi must be greater than lo".into());
    }
    let mut o = Out { s: "{".into(), alias: alias.filter(|a| !a.is_empty()), cache: HashMap::new() };
    o.open("traceEvents", '[');
    write_events(t, window, &mut o);
    o.close(']');
    o.str("displayTimeUnit", "ns");
    o.open("otherData", '{');
    o.str("source", "BTFViewer");
    o.str("timeScale", &t.time_scale);
    o.int("time_min", t.time_min);
    o.int("time_max", t.time_max);
    o.open("btf_meta", '{');
    for (k, v) in &t.meta {
        o.str(k, v);
    }
    o.close('}');
    if let Some((lo, hi)) = window {
        o.int("export_lo", lo);
        o.int("export_hi", hi);
    }
    o.close('}');
    o.close('}');
    Ok(o.s)
}
