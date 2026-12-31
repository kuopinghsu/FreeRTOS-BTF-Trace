//! BTF parser: line-for-line port of `_parse_btf` in `btf_viewer_pkg/parser.py`.

use crate::names::NumOrd;
use crate::io::{read_trace_text, MAX_TRACE_LINE_CHARS};
use crate::model::*;
use crate::names::*;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub const LOD_SUMMARY_BINS: usize = 4096;
pub const LOD_SUMMARY_BINS_ULTRA: usize = 1024;
/// The kernel's own give right after create is not a hold sample. Per kind:
/// a mutex's first give before any take/delete is the kernel's
/// (`xQueueCreateMutex`), however late tracing records it; a semaphore's give
/// counts only within 1 µs of create, in trace-native units.
const POST_CREATE_GIVE_MAX_NS: i64 = 1000;

/// `_post_create_give_window`: 1 µs in trace-native units (unknown unit = ns).
fn post_create_give_window(time_scale: &str) -> f64 {
    crate::timefmt::from_ns(POST_CREATE_GIVE_MAX_NS as f64, time_scale)
}

static META_KEY_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[\w.-]+$").unwrap());
static CREATE_PRI_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^create\s+pri:((?:0[xX][0-9a-fA-F]+|\d+))\s*$").unwrap());
static PRIORITY_STI_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(set_priority|priority_inherit|priority_disinherit)\s+(.+?)\s+pri:((?:0[xX][0-9a-fA-F]+|\d+))\s*$",
    )
    .unwrap()
});
static SYNC_OBJECT_NOTE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(create|take|give|delete|send|recv)(?:\s+(0[xX][0-9a-fA-F]+|\d+))?$").unwrap()
});
/// `_SLICED_RANGE_RE`: of "#sliced lo-hi".
static SLICED_RANGE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(-?[0-9]{1,19})-(-?[0-9]{1,19})$").unwrap());
static INTERVAL_TID_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(\S+)\s+tid:((?:0[xX][0-9a-fA-F]+|\d+))\s*$").unwrap());

/// Progress callback: (pct, message).
pub type Progress<'a> = &'a mut dyn FnMut(u8, &str);

#[derive(Default)]
struct Interner(HashMap<String, Sym>);
impl Interner {
    fn get(&mut self, s: &str) -> Sym {
        if let Some(v) = self.0.get(s) {
            return v.clone();
        }
        let a: Sym = Arc::from(s);
        self.0.insert(s.to_string(), a.clone());
        a
    }
}

/// The two times of a "#sliced lo-hi" line, no further out than `MAX_TIME`.
fn sliced_range(value: &str) -> Option<(i64, i64)> {
    let c = SLICED_RANGE_RE.captures(value)?;
    let max = i128::from(MAX_TIME);
    let time = |i: usize| c[i].parse::<i128>().ok().map(|t| t.clamp(-max, max) as i64);
    Some((time(1)?, time(2)?))
}

pub fn parse_create_priority(note: &str) -> Option<i64> {
    CREATE_PRI_RE
        .captures(note.trim())
        .and_then(|c| try_parse_btf_int(&c[1]))
}

pub fn parse_priority_sti_note(note: &str) -> Option<(String, String, i64)> {
    let c = PRIORITY_STI_RE.captures(note.trim())?;
    let pri = try_parse_btf_int(&c[3])?;
    Some((c[1].to_lowercase(), c[2].trim().to_string(), pri))
}

/// `_parse_interval_note` → (interval_id, task_id, pairing_key)
pub fn parse_interval_note(note: &str) -> (String, Option<String>, String) {
    let t = note.trim();
    let raw = if t.is_empty() { "0" } else { t };
    if let Some(c) = INTERVAL_TID_RE.captures(raw) {
        let iid = c[1].to_string();
        let tok = &c[2];
        let v = parse_int_token(tok, 0);
        let disp = format_int_token_display(tok, v);
        return (iid.clone(), Some(disp), format!("{iid}\0tid:{v}"));
    }
    (raw.to_string(), None, raw.to_string())
}

/// `_normalize_sync_ptr`
pub fn normalize_sync_ptr(raw: Option<&str>) -> String {
    let s = match raw {
        Some(r) if !r.is_empty() => r,
        _ => "0",
    };
    match try_parse_btf_int(s) {
        Some(v) => format!("0x{:x}", (v as u64) & 0xFFFF_FFFF),
        None => "0x0".into(),
    }
}

pub fn parse_sync_object_note(note: &str) -> Option<(String, String)> {
    let c = SYNC_OBJECT_NOTE_RE.captures(note.trim())?;
    Some((
        c[1].to_lowercase(),
        normalize_sync_ptr(c.get(2).map(|m| m.as_str())),
    ))
}

/// `_tag_raw_uint32`
pub fn tag_raw_uint32(note: &str) -> Option<u32> {
    let raw = note.trim();
    if raw.is_empty() {
        return None;
    }
    let l = raw.to_lowercase();
    let v: i128 = if l.starts_with("0x") || l.starts_with("+0x") || l.starts_with("-0x") {
        // int(raw, 0)
        let (neg, rest) = match raw.as_bytes()[0] {
            b'-' => (true, &raw[1..]),
            b'+' => (false, &raw[1..]),
            _ => (false, raw),
        };
        let digits: String = rest[2..].chars().filter(|c| *c != '_').collect();
        let v = i128::from_str_radix(&digits, 16).ok()?;
        if neg {
            -v
        } else {
            v
        }
    } else {
        let f: f64 = parse_python_float(raw)?;
        if !f.is_finite() {
            return None;
        }
        f.trunc() as i128
    };
    Some((v & 0xFFFF_FFFF) as u32)
}

fn parse_python_float(s: &str) -> Option<f64> {
    let t = s.trim();
    let tl = t.to_lowercase();
    if matches!(
        tl.as_str(),
        "inf" | "+inf" | "-inf" | "infinity" | "+infinity" | "-infinity" | "nan" | "+nan" | "-nan"
    ) {
        return None; // int(float('inf')) raises in Python
    }
    t.replace('_', "").parse::<f64>().ok()
}

/// `_interval_instances_cull_nested`
pub fn interval_instances_cull_nested(instances: &[IntervalInstance]) -> Vec<IntervalInstance> {
    if instances.len() <= 1 {
        return instances.to_vec();
    }
    let mut ordered = instances.to_vec();
    ordered.sort_by(|a, b| a.start_ns.cmp(&b.start_ns).then(b.stop_ns.cmp(&a.stop_ns)));
    let mut kept: Vec<IntervalInstance> = Vec::new();
    for inst in ordered {
        while let Some(last) = kept.last() {
            if last.start_ns >= inst.start_ns && last.stop_ns <= inst.stop_ns {
                kept.pop();
            } else {
                break;
            }
        }
        if let Some(last) = kept.last() {
            if inst.start_ns >= last.start_ns && inst.stop_ns <= last.stop_ns {
                continue;
            }
        }
        kept.push(inst);
    }
    kept
}

/// `_make_lod_summary`: of the slices that start in one bin the one that ends
/// last is kept, so that a short slice does not hide a long one.
fn lod_summary(
    segs: &[TaskSegment],
    bins: usize,
    bin_span: f64,
    time_min: i64,
) -> (Vec<TaskSegment>, Vec<i64>) {
    if segs.len() <= bins {
        return (segs.to_vec(), segs.iter().map(|s| s.start).collect());
    }
    let safe = bin_span.max(1e-9);
    let mut out: Vec<TaskSegment> = Vec::new();
    let mut starts = Vec::new();
    let mut prev: f64 = -2.0;
    for s in segs {
        let b = ((s.start - time_min) as f64 / safe).floor();
        if b != prev {
            out.push(s.clone());
            starts.push(s.start);
            prev = b;
        } else if let (Some(last), Some(start)) = (out.last_mut(), starts.last_mut()) {
            if s.end > last.end {
                *last = s.clone();
                *start = s.start;
            }
        }
    }
    (out, starts)
}

pub fn parse_btf(filepath: &str, progress: Option<Progress>) -> Result<BtfTrace, String> {
    let mut noop = |_: u8, _: &str| {};
    let progress: Progress = match progress {
        Some(p) => p,
        None => &mut noop,
    };
    progress(2, "Reading file…");
    let text = read_trace_text(filepath)?;
    let mut t = parse_btf_text(&text, progress)?;
    t.path = filepath.to_string();
    Ok(t)
}

pub fn parse_btf_text(text: &str, progress: Progress) -> Result<BtfTrace, String> {
    let mut meta: IndexMap<String, String> = IndexMap::new();
    let mut time_scale = "ns".to_string();
    let mut t_events_by_time: BTreeMap<i64, Vec<(Sym, Sym, Sym)>> = BTreeMap::new();
    let mut intern = Interner::default();
    let mut sti_events: Vec<StiEvent> = Vec::new();
    let mut tick_notes: Vec<(i64, Option<i64>)> = Vec::new();
    let mut time_min: i64 = 0;
    let mut time_max: i64 = 0;
    let mut first_event = true;
    let mut skipped_lines: usize = 0;
    let mut task_create_raw: IndexMap<String, i64> = IndexMap::new();
    let mut task_create_pri_raw: IndexMap<String, i64> = IndexMap::new();
    // The range of a saved slice. A slice of a slice can name both: the inner one.
    let (mut slice_lo, mut slice_hi) = (-MAX_TIME, MAX_TIME);
    // tick -> (T events of the tick before it in the file, index of the sync event)
    let mut sync_in_tick: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();

    // ---------------- Phase 1: read ----------------
    for (idx, line) in text.split(['\n', '\r']).enumerate() {
        if line.len() > MAX_TRACE_LINE_CHARS {
            return Err(format!(
                "Trace line {} exceeds the {}-character limit",
                crate::io::fmt_thousands(idx as i64 + 1),
                crate::io::fmt_thousands(MAX_TRACE_LINE_CHARS as i64)
            ));
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let stripped = rest.trim_start();
            if let Some(sp) = stripped.find(' ') {
                let key = &stripped[..sp];
                let value = &stripped[sp + 1..];
                if META_KEY_RE.is_match(key) {
                    let value = value.trim().to_string();
                    if key.to_lowercase() == "timescale" {
                        meta.insert("timeScale".into(), value.clone());
                        time_scale = crate::timefmt::normalize_time_scale(&value);
                    } else {
                        if key == "sliced" {
                            if let Some((lo, hi)) = sliced_range(&value) {
                                slice_lo = slice_lo.max(lo);
                                slice_hi = slice_hi.min(hi);
                            }
                        }
                        meta.insert(key.to_string(), value);
                    }
                }
            }
            continue;
        }
        let parts: Vec<&str> = line.splitn(8, ',').collect();
        if parts.len() < 7 {
            continue;
        }
        let Some(t) = try_parse_btf_int(parts[0]).filter(|t| (-MAX_TIME..=MAX_TIME).contains(t)) else {
            skipped_lines += 1;
            continue;
        };
        let note_raw = parts.get(7).map(|s| s.trim()).unwrap_or("");
        let ev_type = parts[3].trim();
        if ev_type != "C" {
            if first_event {
                time_min = t;
                time_max = t;
                first_event = false;
            } else {
                time_min = time_min.min(t);
                time_max = time_max.max(t);
            }
        }
        if ev_type == "T" {
            let source = parts[1].trim();
            let event = parts[6].trim();
            let tgt = intern.get(parts[4].trim());
            if note_raw == "task_create" && !task_create_raw.contains_key(&*tgt) {
                task_create_raw.insert(tgt.to_string(), t);
            }
            let first6: String = note_raw.chars().take(6).collect::<String>().to_lowercase();
            if first6 == "create" {
                if let Some(p) = parse_create_priority(note_raw) {
                    task_create_raw.entry(tgt.to_string()).or_insert(t);
                    task_create_pri_raw.entry(tgt.to_string()).or_insert(p);
                }
            }
            let entry = (intern.get(source), intern.get(event), tgt);
            t_events_by_time.entry(t).or_default().push(entry);
        } else if ev_type == "STI" {
            let target = parts[4].trim();
            if target == "TICK" {
                tick_notes.push((t, try_parse_btf_int(note_raw)));
            } else {
                sti_events.push(StiEvent {
                    time: t,
                    core: intern.get(parts[1].trim()),
                    target: intern.get(target),
                    event: intern.get(parts[6].trim()),
                    note: intern.get(note_raw),
                    runner: intern.get(""),
                });
                if matches!(target, "mutex" | "sem" | "queue") {
                    if let Some(group) = t_events_by_time.get(&t) {
                        sync_in_tick.entry(t).or_default().push((group.len(), sti_events.len() - 1));
                    }
                }
            }
        }
    }

    // Nothing need run or happen at the edges of a slice; what runs at its end
    // runs up to there.
    let slice = (-MAX_TIME < slice_lo && slice_lo < slice_hi && slice_hi < MAX_TIME).then_some((slice_lo, slice_hi));
    if let Some((lo, hi)) = slice {
        time_min = if first_event { lo } else { time_min.min(lo) };
        time_max = if first_event { hi } else { time_max.max(hi) };
    }

    tick_notes.sort_by_key(|p| p.0);
    progress(25, "Reconstructing segments…");

    // ---------------- Phase 2: segments ----------------
    // open_seg emulates a Python dict (insertion order via seq).
    let mut open_seg: HashMap<Sym, (i64, Sym, u64)> = HashMap::new();
    let mut seq: u64 = 0;
    let mut last_core: HashMap<Sym, Sym> = HashMap::new();
    let mut segments: Vec<TaskSegment> = Vec::new();
    let core0: Sym = intern.get("Core_0");

    fn close_seg(
        open: &mut HashMap<Sym, (i64, Sym, u64)>,
        segs: &mut Vec<TaskSegment>,
        task: &Sym,
        end: i64,
    ) {
        if let Some((start, core, _)) = open.remove(task) {
            if end > start {
                segs.push(TaskSegment {
                    task: task.clone(),
                    start,
                    end,
                    core,
                });
            }
        }
    }

    let core_of = |e: &str, intern: &mut Interner| -> Option<Sym> {
        core_from_task_entity(e).map(|c| intern.get(&c))
    };

    for (ts, events) in std::mem::take(&mut t_events_by_time) {
        let mut core_preempts: HashMap<Sym, Sym> = HashMap::new();
        let mut resumed_srcs: HashSet<Sym> = HashSet::new();
        // task -> (position, source)
        let mut last_resume: HashMap<Sym, (usize, Sym)> = HashMap::new();
        let multi = events.len() > 1;
        if multi {
            for (pos, (src, ev, tgt)) in events.iter().enumerate() {
                if &**ev == "preempt" {
                    let sc = if is_core_entity(src) {
                        Some(src.clone())
                    } else {
                        core_of(src, &mut intern)
                    };
                    if let Some(sc) = sc {
                        core_preempts.insert(tgt.clone(), sc);
                    }
                } else if &**ev == "resume" {
                    resumed_srcs.insert(src.clone());
                    last_resume.insert(tgt.clone(), (pos, src.clone()));
                }
            }
        }
        let sync_here = sync_in_tick.get(&ts);
        let mut switched_in: Vec<(Sym, Sym)> = Vec::new(); // (task, core) of each resume
        for (src, ev, tgt) in &events {
            if &**ev != "resume" {
                continue;
            }
            let core: Sym = if let Some(c) = core_preempts.get(src) {
                c.clone()
            } else if is_core_entity(src) {
                src.clone()
            } else if let Some(c) = last_core.get(src) {
                c.clone()
            } else {
                core_of(src, &mut intern)
                    .or_else(|| core_of(tgt, &mut intern))
                    .unwrap_or_else(|| core0.clone())
            };
            close_seg(&mut open_seg, &mut segments, src, ts);
            // _open_seg
            close_seg(&mut open_seg, &mut segments, tgt, ts);
            seq += 1;
            open_seg.insert(tgt.clone(), (ts, core.clone(), seq));
            if sync_here.is_some() {
                switched_in.push((tgt.clone(), core.clone()));
            }
            last_core.insert(tgt.clone(), core);
        }
        for &(before, i) in sync_here.into_iter().flatten() {
            let resumes = events[..before].iter().filter(|e| &*e.1 == "resume").count();
            let here = switched_in[..resumes].iter().rev().find(|(_, core)| *core == sti_events[i].core);
            if let Some((tgt, _)) = here {
                if !tgt.is_empty() && !is_core_entity(tgt) && task_name_part(tgt) != "TICK" {
                    sti_events[i].runner = tgt.clone();
                }
            }
        }
        for (pos, (src, ev, tgt)) in events.iter().enumerate() {
            if &**ev != "preempt" {
                continue;
            }
            // A preempt of the run before the task's resume in this tick must not
            // close the run that the resume opened. It is one if the resume comes
            // later in the file, or on another core: files put together per core
            // may have the lines of a tick reversed.
            if let Some((resume_pos, resume_src)) = last_resume.get(tgt) {
                if *resume_pos > pos || (src != resume_src && is_core_entity(src) && is_core_entity(resume_src)) {
                    continue;
                }
            }
            if !resumed_srcs.contains(tgt) {
                close_seg(&mut open_seg, &mut segments, tgt, ts);
                if is_core_entity(src) {
                    last_core.insert(tgt.clone(), src.clone());
                } else if let Some(sc) = core_of(src, &mut intern) {
                    last_core.insert(tgt.clone(), sc);
                }
            }
        }
    }
    // Logs joined core by core are not in time order; the lookups by view need
    // it. Stable: the events of one tick stay as in the file. (Not earlier:
    // `sync_in_tick` holds places in this list.)
    sti_events.sort_by_key(|e| e.time);
    let open_at_end_tasks: HashSet<String> = open_seg
        .iter()
        .filter(|(_, (s, _, _))| time_max > *s)
        .map(|(k, _)| k.to_string())
        .collect();
    let mut remaining: Vec<(Sym, u64)> = open_seg.iter().map(|(k, v)| (k.clone(), v.2)).collect();
    remaining.sort_by_key(|x| x.1);
    for (task, _) in remaining {
        close_seg(&mut open_seg, &mut segments, &task, time_max);
    }

    if skipped_lines > 0 {
        meta.insert("_skipped_lines".into(), skipped_lines.to_string());
    }
    if let Some(ver) = meta.get("version").cloned() {
        if !ver.is_empty() {
            let major = ver.split('.').next().unwrap_or("");
            match major.trim().parse::<i64>() {
                Ok(2) => {}
                Ok(_) => {
                    meta.insert(
                        "_version_warning".into(),
                        format!("Unsupported BTF format version: {ver} (expected 2.x)"),
                    );
                }
                Err(_) => {
                    meta.insert(
                        "_version_warning".into(),
                        format!("Unrecognized BTF version: {ver}"),
                    );
                }
            }
        }
    }

    progress(55, "Building lookup tables…");

    // ---------------- Phase 3: lookup tables ----------------
    let mut mk_cache: IndexMap<Sym, String> = IndexMap::new();
    let mut segs_by_mk: IndexMap<String, Vec<TaskSegment>> = IndexMap::new();
    let mut core_segs_build: IndexMap<String, Vec<TaskSegment>> = IndexMap::new();
    let mut cn_set: HashSet<String> = HashSet::new();
    let mut name_cache: HashMap<Sym, String> = HashMap::new();
    for seg in &segments {
        if is_core_entity(&seg.task) || seg.task.is_empty() {
            continue;
        }
        let mk = match mk_cache.get(&seg.task) {
            Some(m) => m.clone(),
            None => {
                let m = task_merge_key(&seg.task);
                mk_cache.insert(seg.task.clone(), m.clone());
                m
            }
        };
        segs_by_mk.entry(mk).or_default().push(seg.clone());
        let tname = name_cache
            .entry(seg.task.clone())
            .or_insert_with(|| task_name_part(&seg.task));
        if tname != "TICK" {
            core_segs_build
                .entry(seg.core.to_string())
                .or_default()
                .push(seg.clone());
            cn_set.insert(seg.core.to_string());
        }
    }
    let mut mk_repr: IndexMap<String, String> = IndexMap::new();
    for (raw, mk) in &mk_cache {
        mk_repr.entry(mk.clone()).or_insert_with(|| raw.to_string());
    }
    let tick_mk = task_merge_key("TICK");
    let mut tasks: Vec<String> = mk_repr.keys().filter(|m| **m != tick_mk).cloned().collect();
    tasks.sort_by_cached_key(|mk| task_sort_key(&mk_repr[mk]));

    let sti = build_sti_derived(&sti_events);

    for lst in segs_by_mk.values_mut() {
        lst.sort_by_key(|s| s.start);
    }
    let (migrations, migrations_by_mk) = build_migration_index(&segs_by_mk);
    progress(61, "Indexing migrations…");
    let migration_times: Vec<i64> = migrations.iter().map(|m| m.ns).collect();
    let migrated_mks: HashSet<String> = migrations_by_mk.keys().cloned().collect();

    let mut core_names: Vec<String> = cn_set.into_iter().collect();
    core_names.sort_by_cached_key(|c| core_sort_key(c));

    progress(62, "Sorting core segments…");
    let mut core_segs: IndexMap<String, Vec<TaskSegment>> = IndexMap::new();
    let mut core_task_order: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut core_task_segs: IndexMap<String, IndexMap<String, Vec<TaskSegment>>> = IndexMap::new();
    let mut core_seg_starts: HashMap<String, Vec<i64>> = HashMap::new();
    for c in &core_names {
        let mut segs = core_segs_build.swap_remove(c).unwrap_or_default();
        segs.sort_by_key(|s| s.start);
        core_seg_starts.insert(c.clone(), segs.iter().map(|s| s.start).collect());
        let mut tsm: IndexMap<String, Vec<TaskSegment>> = IndexMap::new();
        for s in &segs {
            tsm.entry(s.task.to_string()).or_default().push(s.clone());
        }
        let mut order: Vec<String> = tsm.keys().cloned().collect();
        order.sort_by_cached_key(|r| task_sort_key(r));
        core_task_order.insert(c.clone(), order);
        core_task_segs.insert(c.clone(), tsm);
        core_segs.insert(c.clone(), segs);
    }

    let mut task_create_times: IndexMap<String, i64> = IndexMap::new();
    let mut task_create_repr: IndexMap<String, String> = IndexMap::new();
    for (raw, ct) in &task_create_raw {
        let mk = mk_cache
            .get(raw.as_str())
            .cloned()
            .unwrap_or_else(|| task_merge_key(raw));
        match task_create_times.get(&mk) {
            Some(prev) if *prev <= *ct => {}
            _ => {
                task_create_times.insert(mk.clone(), *ct);
            }
        }
        task_create_repr.entry(mk).or_insert_with(|| raw.clone());
    }

    let mk_cache_str: HashMap<String, String> = mk_cache
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    let (task_base_priority, priority_episodes, priority_by_mk, has_priority) = build_priority_data(
        &sti_events,
        &task_create_pri_raw,
        time_max,
        &mk_cache_str,
        &mk_repr,
    );
    let (sync_objects, sync_issues, has_sync) =
        build_sync_object_data(&sti_events, &core_segs, &mk_repr, time_max, &time_scale);

    // ---------------- Phase 4: LOD ----------------
    let mut drawn = drawable_time_range(&segments, &sti_events, &tick_notes);
    if let Some((slo, shi)) = slice {
        drawn = Some(drawn.map_or((slo, shi), |(lo, hi)| (lo.min(slo), hi.max(shi))));
    }
    if let Some((lo, hi)) = drawn {
        time_min = lo;
        time_max = hi;
    }
    let span = (time_max - time_min).max(1) as f64;
    let lod_px = span / LOD_SUMMARY_BINS as f64;
    let lod_ultra_px = span / LOD_SUMMARY_BINS_ULTRA as f64;
    progress(70, "Building task LOD summaries…");

    let mut t = BtfTrace {
        time_scale,
        time_min,
        time_max,
        seg_lod_timescale_per_px: lod_px,
        seg_lod_ultra_timescale_per_px: lod_ultra_px,
        ..Default::default()
    };
    for (mk, lst) in &segs_by_mk {
        t.seg_start_by_merge_key
            .insert(mk.clone(), lst.iter().map(|s| s.start).collect());
        let (lod, ls) = lod_summary(lst, LOD_SUMMARY_BINS, lod_px, time_min);
        let (u, us) = lod_summary(&lod, LOD_SUMMARY_BINS_ULTRA, lod_ultra_px, time_min);
        t.seg_lod_by_merge_key.insert(mk.clone(), lod);
        t.seg_lod_starts_by_merge_key.insert(mk.clone(), ls);
        t.seg_lod_ultra_by_merge_key.insert(mk.clone(), u);
        t.seg_lod_ultra_starts_by_merge_key.insert(mk.clone(), us);
    }
    progress(80, "Building core LOD summaries…");
    for c in &core_names {
        let (lod, ls) = lod_summary(&core_segs[c], LOD_SUMMARY_BINS, lod_px, time_min);
        let (u, us) = lod_summary(&lod, LOD_SUMMARY_BINS_ULTRA, lod_ultra_px, time_min);
        t.core_seg_lod.insert(c.clone(), lod);
        t.core_seg_lod_starts.insert(c.clone(), ls);
        t.core_seg_lod_ultra.insert(c.clone(), u);
        t.core_seg_lod_ultra_starts.insert(c.clone(), us);
    }
    progress(88, "Building per-task core LOD summaries…");
    for c in &core_names {
        let mut st = HashMap::new();
        let mut l1 = HashMap::new();
        let mut l1s = HashMap::new();
        let mut l2 = HashMap::new();
        let mut l2s = HashMap::new();
        for (tn, tsegs) in &core_task_segs[c] {
            st.insert(tn.clone(), tsegs.iter().map(|s| s.start).collect());
            let (lod, ls) = lod_summary(tsegs, LOD_SUMMARY_BINS, lod_px, time_min);
            let (u, us) = lod_summary(&lod, LOD_SUMMARY_BINS_ULTRA, lod_ultra_px, time_min);
            l1.insert(tn.clone(), lod);
            l1s.insert(tn.clone(), ls);
            l2.insert(tn.clone(), u);
            l2s.insert(tn.clone(), us);
        }
        t.core_task_seg_starts.insert(c.clone(), st);
        t.core_task_seg_lod.insert(c.clone(), l1);
        t.core_task_seg_lod_starts.insert(c.clone(), l1s);
        t.core_task_seg_lod_ultra.insert(c.clone(), l2);
        t.core_task_seg_lod_ultra_starts.insert(c.clone(), l2s);
    }
    for (ch, evs) in &sti.by_target {
        t.sti_starts_by_target
            .insert(ch.clone(), evs.iter().map(|e| e.time).collect());
    }
    progress(95, "Finalising…");

    let total = (time_max - time_min).max(1) as f64;
    for c in &core_names {
        let active: i64 = core_segs[c]
            .iter()
            .filter(|s| {
                let n = name_cache
                    .get(&s.task)
                    .cloned()
                    .unwrap_or_else(|| task_name_part(&s.task));
                n != "TICK" && !is_idle_task_name(&n)
            })
            .map(|s| s.end - s.start)
            .sum();
        t.core_util_pct
            .insert(c.clone(), 100.0 * active as f64 / total);
    }
    progress(97, "Culling interval instances…");
    for (iid, insts) in &sti.by_id {
        t.interval_instances_culled_by_id
            .insert(iid.clone(), interval_instances_cull_nested(insts));
    }
    for (mk, segs) in &segs_by_mk {
        let raw = mk_repr.get(mk).cloned().unwrap_or_else(|| mk.clone());
        let tname = task_name_part(&raw);
        if is_idle_task_name(&tname) || tname == "TICK" {
            continue;
        }
        let ns: i64 = segs.iter().map(|s| s.end - s.start).sum();
        if ns > 0 {
            t.task_cpu_ns.insert(mk.clone(), ns);
        }
    }

    t.lock_bounce_migration_ns = build_lock_bounce_migration_set(&migrations_by_mk, &sync_objects);
    t.tasks = tasks;
    t.segments = segments;
    t.sti_event_times = {
        let mut v: Vec<i64> = sti_events.iter().map(|e| e.time).collect();
        v.sort_unstable();
        v
    };
    t.sti_events = sti_events;
    t.sti_channels = sti.channels;
    t.sti_events_by_target = sti.by_target;
    t.meta = meta;
    t.seg_map_by_merge_key = segs_by_mk;
    t.core_names = core_names;
    t.core_segs = core_segs;
    t.core_task_order = core_task_order;
    t.core_task_segs = core_task_segs;
    t.task_repr = mk_repr;
    t.core_seg_starts = core_seg_starts;
    t.task_create_times = task_create_times;
    t.task_create_repr = task_create_repr;
    t.tick_sti_times = tick_notes.iter().map(|p| p.0).collect();
    t.tick_sti_counts = tick_notes.iter().map(|p| p.1).collect();
    t.migrations = migrations;
    t.migrations_by_mk = migrations_by_mk;
    t.migration_times = migration_times;
    t.migrated_mks = migrated_mks;
    t.interval_instances = sti.instances;
    t.interval_ids = sti.ids;
    t.interval_instances_by_id = sti.by_id;
    t.interval_marker_by_id = sti.marker_by_id;
    t.interval_unmatched_starts = sti.unmatched;
    t.interval_unmatched_stops = sti.unmatched_stops;
    t.open_at_end_tasks = open_at_end_tasks;
    t.tag_channels = sti.tag_channels;
    t.tag_samples_by_channel = sti.tag_by_ch;
    t.task_base_priority = task_base_priority;
    t.priority_episodes = priority_episodes;
    t.priority_episodes_by_mk = priority_by_mk;
    t.has_priority_instrumentation = has_priority;
    t.sync_objects = sync_objects;
    t.sync_issues = sync_issues;
    t.has_sync_object_instrumentation = has_sync;

    progress(99, "Preparing statistics…");
    let (ctx, gaps) = scheduling_stats(&t, None, None);
    t.sched_ctx_switches = ctx;
    t.sched_core_gaps = gaps;
    Ok(t)
}

fn drawable_time_range(
    segs: &[TaskSegment],
    sti: &[StiEvent],
    ticks: &[(i64, Option<i64>)],
) -> Option<(i64, i64)> {
    let mut lo: Option<i64> = None;
    let mut hi: Option<i64> = None;
    let mut upd = |a: i64, b: i64| {
        lo = Some(lo.map_or(a, |v| v.min(a)));
        hi = Some(hi.map_or(b, |v| v.max(b)));
    };
    for s in segs {
        upd(s.start, s.end);
    }
    for e in sti {
        upd(e.time, e.time);
    }
    for (t, _) in ticks {
        upd(*t, *t);
    }
    match (lo, hi) {
        (Some(l), Some(h)) if h > l => Some((l, h)),
        _ => None,
    }
}

pub struct StiDerived {
    pub channels: Vec<String>,
    pub by_target: IndexMap<String, Vec<StiEvent>>,
    pub instances: Vec<IntervalInstance>,
    pub ids: Vec<String>,
    pub by_id: IndexMap<String, Vec<IntervalInstance>>,
    pub unmatched: usize,
    pub marker_by_id: IndexMap<String, IntervalMarkerRow>,
    pub tag_channels: Vec<String>,
    pub tag_by_ch: IndexMap<String, Vec<TagSample>>,
    pub unmatched_stops: usize,
}

/// `_build_sti_derived`
pub fn build_sti_derived(sti_events: &[StiEvent]) -> StiDerived {
    let mut by_target: IndexMap<String, Vec<StiEvent>> = IndexMap::new();
    let mut channel_set: HashSet<String> = HashSet::new();
    struct Marker {
        time: i64,
        is_start: bool,
        ev_idx: usize,
        display_id: String,
        task_id: Option<String>,
        pair_key: String,
    }
    let mut markers: Vec<Marker> = Vec::new();
    let mut tag_by_ch: IndexMap<String, Vec<TagSample>> = IndexMap::new();
    for (i, ev) in sti_events.iter().enumerate() {
        let tgt = &*ev.target;
        by_target
            .entry(tgt.to_string())
            .or_default()
            .push(ev.clone());
        if tgt == "interval_start" || tgt == "interval_stop" {
            let (iid, task_id, pair_key) = parse_interval_note(&ev.note);
            let display_id = if task_id.is_some() {
                iid
            } else {
                pair_key.clone()
            };
            let is_start = tgt == "interval_start";
            markers.push(Marker {
                time: ev.time,
                is_start,
                ev_idx: i,
                display_id,
                task_id,
                pair_key,
            });
        } else {
            channel_set.insert(tgt.to_string());
            if is_tag_sti_channel(tgt) {
                if let Some(v) = tag_raw_uint32(&ev.note) {
                    tag_by_ch
                        .entry(tgt.to_string())
                        .or_default()
                        .push(TagSample {
                            channel: tgt.to_string(),
                            time_ns: ev.time,
                            value: v as f64,
                            core: ev.core.to_string(),
                            raw_value: ev.note.to_string(),
                            raw_uint32: v,
                        });
                }
            }
        }
    }
    let mut channels: Vec<String> = channel_set.into_iter().collect();
    channels.sort_by_cached_key(|c| sti_channel_sort_key(c));

    // Markers of one tick stay as in the file: a stop before the next start
    // closes the earlier interval.
    markers.sort_by_key(|m| m.time);
    let mut open_stacks: IndexMap<String, Vec<usize>> = IndexMap::new();
    let mut instances = Vec::new();
    let mut unmatched_stops = 0;
    let mut marker_by_id: IndexMap<String, IntervalMarkerRow> = IndexMap::new();
    for m in &markers {
        let ev = &sti_events[m.ev_idx];
        marker_by_id
            .entry(m.display_id.clone())
            .or_default()
            .events
            .push((ev.time, m.is_start));
        if m.is_start {
            open_stacks
                .entry(m.pair_key.clone())
                .or_default()
                .push(m.ev_idx);
        } else {
            let stack = open_stacks.get_mut(&m.pair_key);
            match stack {
                Some(s) if !s.is_empty() => {
                    let si = s.pop().unwrap();
                    let sev = &sti_events[si];
                    if ev.time >= sev.time {
                        instances.push(IntervalInstance {
                            id: m.display_id.clone(),
                            start_ns: sev.time,
                            stop_ns: ev.time,
                            start_core: sev.core.to_string(),
                            stop_core: ev.core.to_string(),
                            task_id: m.task_id.clone(),
                        });
                    }
                }
                _ => unmatched_stops += 1,
            }
        }
    }
    let unmatched = open_stacks.values().map(|s| s.len()).sum();
    for row in marker_by_id.values_mut() {
        row.times = row.events.iter().map(|e| e.0).collect();
    }
    let mut by_id: IndexMap<String, Vec<IntervalInstance>> = IndexMap::new();
    for inst in &instances {
        by_id.entry(inst.id.clone()).or_default().push(inst.clone());
    }
    for l in by_id.values_mut() {
        l.sort_by_key(|i| (i.start_ns, i.stop_ns));
    }
    let mut ids: Vec<String> = by_id.keys().cloned().collect();
    ids.sort_by(|a, b| {
        let ka = a
            .parse::<i64>()
            .map(|v| (0, v, String::new()))
            .unwrap_or((1, 0, a.clone()));
        let kb = b
            .parse::<i64>()
            .map(|v| (0, v, String::new()))
            .unwrap_or((1, 0, b.clone()));
        ka.cmp(&kb)
    });
    for l in tag_by_ch.values_mut() {
        l.sort_by(|a, b| {
            a.time_ns
                .cmp(&b.time_ns)
                .then(a.value.num_cmp(&b.value))
        });
    }
    let mut tag_channels: Vec<String> = tag_by_ch.keys().cloned().collect();
    tag_channels.sort_by_cached_key(|c| sti_channel_sort_key(c));
    StiDerived {
        channels,
        by_target,
        instances,
        ids,
        by_id,
        unmatched,
        marker_by_id,
        tag_channels,
        tag_by_ch,
        unmatched_stops,
    }
}

/// `_build_migration_index`
pub fn build_migration_index(
    segs_by_mk: &IndexMap<String, Vec<TaskSegment>>,
) -> (Vec<MigrationEvent>, IndexMap<String, Vec<MigrationEvent>>) {
    let mut migs = Vec::new();
    let mut by_mk: IndexMap<String, Vec<MigrationEvent>> = IndexMap::new();
    for (mk, segs) in segs_by_mk {
        if segs.len() < 2 {
            continue;
        }
        let tname = task_name_part(&segs[0].task);
        if is_idle_task_name(&tname) || tname == "TICK" {
            continue;
        }
        for w in segs.windows(2) {
            let (p, n) = (&w[0], &w[1]);
            if p.core == n.core {
                continue;
            }
            let ev = MigrationEvent {
                ns: p.end,
                merge_key: mk.clone(),
                from_core: p.core.to_string(),
                to_core: n.core.to_string(),
                gap_ns: (n.start - p.end).max(0),
            };
            migs.push(ev.clone());
            by_mk.entry(mk.clone()).or_default().push(ev);
        }
    }
    migs.sort_by_key(|m| m.ns);
    (migs, by_mk)
}

fn priority_medium_blockers(
    base: i64,
    peak: i64,
    task_base_priority: &IndexMap<String, i64>,
    holder: &str,
    task_repr: &IndexMap<String, String>,
) -> Vec<String> {
    if peak <= base {
        return vec![];
    }
    let mut out: Vec<String> = task_base_priority
        .iter()
        .filter(|(mk, pri)| mk.as_str() != holder && base < **pri && **pri < peak)
        .map(|(mk, _)| task_display_name(task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk)))
        .collect();
    out.sort();
    out
}

/// `_build_priority_data`
pub fn build_priority_data(
    sti_events: &[StiEvent],
    create_pri_by_raw: &IndexMap<String, i64>,
    time_max: i64,
    raw_to_mk: &HashMap<String, String>,
    task_repr: &IndexMap<String, String>,
) -> (
    IndexMap<String, i64>,
    Vec<PriorityEpisode>,
    IndexMap<String, Vec<PriorityEpisode>>,
    bool,
) {
    let mut base_pri: IndexMap<String, i64> = IndexMap::new();
    for (raw, pri) in create_pri_by_raw {
        let mk = raw_to_mk
            .get(raw)
            .cloned()
            .unwrap_or_else(|| task_merge_key(raw));
        base_pri.entry(mk).or_insert(*pri);
    }
    let mut changes: HashMap<String, Vec<(i64, i64, String)>> = HashMap::new();
    for ev in sti_events {
        if &*ev.target != "task" {
            continue;
        }
        if let Some((kind, r, p)) = parse_priority_sti_note(&ev.note) {
            changes
                .entry(task_merge_key(r.trim()))
                .or_default()
                .push((ev.time, p, kind));
        }
    }
    let has = !base_pri.is_empty() && changes.values().any(|v| !v.is_empty());
    if !has {
        return (base_pri, vec![], IndexMap::new(), false);
    }
    let mut episodes: Vec<PriorityEpisode> = Vec::new();
    let mut by_mk: IndexMap<String, Vec<PriorityEpisode>> = IndexMap::new();
    let pattern_label = |base: i64, peak: i64, inherited: bool, medium: &[String]| -> String {
        let names = || {
            let n = medium
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let extra = if medium.len() > 2 {
                format!(" +{}", medium.len() - 2)
            } else {
                String::new()
            };
            format!("{n}{extra}")
        };
        if inherited {
            if !medium.is_empty() {
                return format!("Mutex inherit L/M/H ({})", names());
            }
            return "Mutex inherit".into();
        }
        if !medium.is_empty() {
            return format!("L/M/H ({})", names());
        }
        if peak > base {
            return "Boost".into();
        }
        "—".into()
    };
    for (mk, &base) in &base_pri {
        let Some(ch) = changes.get(mk) else { continue };
        if ch.is_empty() {
            continue;
        }
        let mut ch = ch.clone();
        ch.sort_by_key(|c| c.0);
        let mut effective = base;
        let mut open: Option<(i64, i64, bool)> = None;
        let mut close = |open: &mut Option<(i64, i64, bool)>, stop: i64, truncated: bool| {
            let Some((start, peak, inherited)) = *open else {
                return;
            };
            *open = None;
            if stop <= start {
                return;
            }
            let medium = priority_medium_blockers(base, peak, &base_pri, mk, task_repr);
            let raw = task_repr.get(mk).map(|s| s.as_str()).unwrap_or(mk);
            let ep = PriorityEpisode {
                mk: mk.clone(),
                task_label: task_display_name(raw),
                base_pri: base,
                peak_pri: peak,
                start_ns: start,
                stop_ns: stop,
                inherited,
                inversion_suspect: !medium.is_empty(),
                pattern: pattern_label(base, peak, inherited, &medium),
                medium_tasks: medium,
                truncated,
            };
            episodes.push(ep.clone());
            by_mk.entry(mk.clone()).or_default().push(ep);
        };
        for (t, new_pri, kind) in ch {
            let prev = effective;
            effective = new_pri;
            let inh = kind == "priority_inherit";
            if effective > base && prev <= base {
                open = Some((t, effective, inh));
            } else if let Some((s, mut peak, mut inherited)) = open {
                if effective > peak {
                    peak = effective;
                }
                if inh {
                    inherited = true;
                }
                open = Some((s, peak, inherited));
                // A disinherit can stop halfway, at the priority of a task
                // that still waits.
                if effective <= base {
                    close(&mut open, t, false);
                }
            }
        }
        if open.is_some() {
            close(&mut open, time_max, true);
        }
    }
    episodes.sort_by_key(|e| (e.start_ns, e.stop_ns));
    (base_pri, episodes, by_mk, true)
}

fn sync_span_kind(kind: &str, take_first: bool) -> &'static str {
    match kind {
        "queue" => "queue_send_recv",
        "sem" => {
            if take_first {
                "sem_take_give"
            } else {
                "sem_give_take"
            }
        }
        _ => "mutex_hold",
    }
}

#[derive(Clone)]
struct SyncRec {
    time_ns: i64,
    task_mk: Option<String>,
    task_label: String,
    core: String,
}

/// `_build_sync_object_data`
pub fn build_sync_object_data(
    sti_events: &[StiEvent],
    core_segs: &IndexMap<String, Vec<TaskSegment>>,
    task_repr: &IndexMap<String, String>,
    time_max: i64,
    time_scale: &str,
) -> (IndexMap<String, SyncObject>, Vec<SyncIssue>, bool) {
    let post_create_max = post_create_give_window(time_scale);
    let mut events: Vec<(&StiEvent, String, String)> = sti_events
        .iter()
        .filter(|e| matches!(&*e.target, "mutex" | "sem" | "queue"))
        .filter_map(|e| parse_sync_object_note(&e.note).map(|(a, p)| (e, a, p)))
        .collect();
    events.sort_by_key(|e| e.0.time); // one tick: as in the file
    if events.is_empty() {
        return (IndexMap::new(), vec![], false);
    }
    struct Obj {
        o: SyncObject,
        open_takes: Vec<SyncRec>,
        open_gives: Vec<SyncRec>,
        /// Python `mutex_init_pending`: kernel post-create give not seen yet.
        init_pending: bool,
    }
    let empty = |kind: &str, ptr: &str| Obj {
        o: SyncObject {
            key: format!("{kind}:{ptr}"),
            kind: kind.to_string(),
            ptr: ptr.to_string(),
            create_ns: None,
            delete_ns: None,
            holds: vec![],
            issues: vec![],
            waiters: Default::default(),
            max_nest: 0,
            generation: 1,
            post_create_gives: 0,
        },
        open_takes: vec![],
        open_gives: vec![],
        init_pending: false,
    };
    let issue = |kind: &str, sev: &'static str, r: &SyncRec, detail: String| SyncIssue {
        kind: kind.into(),
        severity: sev,
        time_ns: r.time_ns,
        core: r.core.clone(),
        task_mk: r.task_mk.clone(),
        task_label: r.task_label.clone(),
        detail,
        obj_key: None,
        ptr: String::new(),
        kind_label: String::new(),
        objects: vec![],
    };
    let record_hold =
        |o: &mut SyncObject, take: &SyncRec, give: &SyncRec, take_first: bool, cross: bool| {
            let (start, stop) = if take_first {
                (take, give)
            } else {
                (give, take)
            };
            o.holds.push(SyncHold {
                start_ns: start.time_ns,
                stop_ns: stop.time_ns,
                duration_ns: stop.time_ns - start.time_ns,
                holder_mk: take.task_mk.clone(),
                holder_label: take.task_label.clone(),
                take_core: take.core.clone(),
                give_core: give.core.clone(),
                signal: !take_first,
                span_kind: sync_span_kind(&o.kind, take_first),
                cross_task: cross,
            });
        };
    let mut objects: IndexMap<String, Obj> = IndexMap::new();
    let mut cursor: HashMap<String, usize> = HashMap::new();
    let mut task_mk_at = |core: &str, t: i64| -> Option<String> {
        let segs = core_segs.get(core)?;
        if segs.is_empty() {
            return None;
        }
        let i = cursor.entry(core.to_string()).or_insert(0);
        while *i < segs.len() && segs[*i].end < t {
            *i += 1;
        }
        if *i >= segs.len() {
            return None;
        }
        let s = &segs[*i];
        if s.start > t || s.end < t {
            return None;
        }
        Some(task_merge_key(&s.task))
    };

    for (ev, action, ptr) in events {
        let key = format!("{}:{}", ev.target, ptr);
        let task_mk =
            if ev.runner.is_empty() { task_mk_at(&ev.core, ev.time) } else { Some(task_merge_key(&ev.runner)) };
        let task_label = match &task_mk {
            Some(mk) => {
                let raw = if ev.runner.is_empty() { mk.as_str() } else { &*ev.runner };
                task_display_name(task_repr.get(mk).map_or(raw, |s| s.as_str()))
            }
            None => "?".into(),
        };
        let rec = SyncRec {
            time_ns: ev.time,
            task_mk: task_mk.clone(),
            task_label: task_label.clone(),
            core: ev.core.to_string(),
        };
        if action == "create" {
            let mut obj = empty(&ev.target, &ptr);
            obj.o.create_ns = Some(ev.time);
            obj.init_pending = obj.o.kind == "mutex";
            if let Some(prev) = objects.get(&key) {
                if !prev.o.holds.is_empty()
                    || !prev.o.issues.is_empty()
                    || prev.o.create_ns.is_some()
                    || prev.o.delete_ns.is_some()
                {
                    // Python: objects[prev.key] = prev (appended); objects[key] = obj (keeps slot).
                    let gen = prev.o.generation;
                    obj.o.generation = gen + 1;
                    let mut prev = std::mem::replace(objects.get_mut(&key).unwrap(), obj);
                    prev.o.key = format!("{key}#{gen}");
                    let pk = prev.o.key.clone();
                    objects.insert(pk, prev);
                    continue;
                }
            }
            objects.insert(key, obj);
            continue;
        }
        if !objects.contains_key(&key) {
            objects.insert(key.clone(), empty(&ev.target, &ptr));
        }
        let obj = objects.get_mut(&key).unwrap();
        match action.as_str() {
            "take" | "recv" => {
                obj.init_pending = false;
                if obj.o.kind == "sem" && !obj.open_gives.is_empty() {
                    let give = obj.open_gives.remove(0);
                    record_hold(&mut obj.o, &rec, &give, false, false);
                } else if obj.o.kind == "queue" && !obj.open_gives.is_empty() {
                    let send = obj.open_gives.remove(0);
                    record_hold(&mut obj.o, &send, &rec, true, false);
                } else {
                    if let (Some(last), Some(mk)) = (obj.open_takes.last(), &task_mk) {
                        if last.task_mk.as_ref() != Some(mk) {
                            obj.o.waiters.insert(mk.clone());
                        }
                    }
                    obj.open_takes.push(rec);
                    obj.o.max_nest = obj.o.max_nest.max(obj.open_takes.len());
                }
            }
            "give" | "send" => {
                if action == "give" {
                    // `_is_post_create_kernel_give`
                    let kernel_give = if obj.o.kind == "mutex" {
                        std::mem::replace(&mut obj.init_pending, false)
                    } else {
                        obj.o
                            .create_ns
                            .map(|c| ((ev.time - c) as f64) <= post_create_max)
                            .unwrap_or(false)
                    };
                    if kernel_give {
                        obj.o.post_create_gives += 1;
                        continue;
                    }
                }
                if obj.o.kind == "mutex" {
                    if obj.open_takes.is_empty() {
                        obj.o.issues.push(issue(
                            "orphan_give",
                            "error",
                            &rec,
                            "give without matching take".into(),
                        ));
                    } else {
                        let take = obj.open_takes.pop().unwrap();
                        let cross =
                            matches!((&take.task_mk, &task_mk), (Some(a), Some(b)) if a != b);
                        if cross {
                            obj.o.issues.push(issue(
                                "cross_task_give",
                                "warning",
                                &rec,
                                format!("give by {}, held by {}", task_label, take.task_label),
                            ));
                        }
                        record_hold(&mut obj.o, &take, &rec, true, cross);
                        if !take.core.is_empty() && !rec.core.is_empty() && take.core != rec.core {
                            obj.o.issues.push(issue(
                                "CORE_MIGRATION_WHILE_HELD",
                                "warning",
                                &rec,
                                format!("Lock bounced from {} to {}", take.core, ev.core),
                            ));
                        }
                    }
                } else if obj.o.kind == "queue" {
                    obj.open_gives.push(rec);
                } else if !obj.open_takes.is_empty() {
                    let take = obj.open_takes.remove(0);
                    record_hold(&mut obj.o, &take, &rec, true, false);
                } else {
                    obj.open_gives.push(rec);
                }
            }
            "delete" => {
                obj.init_pending = false;
                obj.o.delete_ns = Some(ev.time);
                if !obj.open_takes.is_empty() {
                    let n = obj.open_takes.len();
                    obj.o.issues.push(issue(
                        "delete_while_held",
                        "warning",
                        &rec,
                        format!("delete while {n} take(s) unmatched"),
                    ));
                }
                obj.open_takes.clear();
                obj.open_gives.clear();
            }
            _ => {}
        }
    }

    let mut end_mutex_holds: Vec<(String, Option<String>)> = Vec::new();
    for obj in objects.values_mut() {
        for take in std::mem::take(&mut obj.open_takes) {
            obj.o.issues.push(issue(
                "unmatched_take",
                "warning",
                &take,
                "take without matching give before trace end".into(),
            ));
            if obj.o.kind == "mutex" {
                end_mutex_holds.push((obj.o.key.clone(), take.task_mk.clone()));
            }
        }
        let is_q = obj.o.kind == "queue";
        for give in std::mem::take(&mut obj.open_gives) {
            let (k, d) = if is_q {
                (
                    "unmatched_send",
                    "send without matching recv before trace end",
                )
            } else {
                (
                    "unmatched_give",
                    "give without matching take before trace end",
                )
            };
            obj.o.issues.push(issue(k, "warning", &give, d.into()));
        }
    }
    let holders: HashSet<&String> = end_mutex_holds
        .iter()
        .filter_map(|h| h.1.as_ref())
        .collect();
    let mut global: Vec<SyncIssue> = Vec::new();
    if end_mutex_holds.len() >= 2 && holders.len() >= 2 {
        global.push(SyncIssue {
            kind: "deadlock_risk".into(),
            severity: "warning",
            time_ns: time_max,
            core: String::new(),
            task_mk: None,
            task_label: String::new(),
            detail: format!(
                "{} mutex(es) still held by {} tasks at trace end",
                end_mutex_holds.len(),
                holders.len()
            ),
            obj_key: None,
            ptr: String::new(),
            kind_label: "mutex".into(),
            objects: end_mutex_holds.iter().map(|h| h.0.clone()).collect(),
        });
    }
    let mut out_objs: IndexMap<String, SyncObject> = IndexMap::new();
    let mut issues: Vec<SyncIssue> = Vec::new();
    for (k, obj) in objects {
        for iss in &obj.o.issues {
            let mut i = iss.clone();
            i.obj_key = Some(obj.o.key.clone());
            i.ptr = obj.o.ptr.clone();
            i.kind_label = obj.o.kind.clone();
            issues.push(i);
        }
        out_objs.insert(k, obj.o);
    }
    issues.extend(global);
    issues.sort_by(|a, b| {
        a.time_ns.cmp(&b.time_ns).then_with(|| {
            a.obj_key
                .clone()
                .unwrap_or_default()
                .cmp(&b.obj_key.clone().unwrap_or_default())
        })
    });
    (out_objs, issues, true)
}

/// Merge key -> times of the holder's migrations while it held a mutex across
/// two cores.
fn build_lock_bounce_migration_set(
    migs_by_mk: &IndexMap<String, Vec<MigrationEvent>>,
    objs: &IndexMap<String, SyncObject>,
) -> HashMap<String, HashSet<i64>> {
    let mut out: HashMap<String, HashSet<i64>> = HashMap::new();
    for o in objs.values() {
        if o.kind != "mutex" {
            continue;
        }
        for h in &o.holds {
            if h.take_core.is_empty() || h.give_core.is_empty() || h.take_core == h.give_core {
                continue;
            }
            let Some(mk) = &h.holder_mk else { continue };
            for m in migs_by_mk.get(mk).map(|v| v.as_slice()).unwrap_or(&[]) {
                if h.start_ns <= m.ns && m.ns <= h.stop_ns {
                    out.entry(mk.clone()).or_default().insert(m.ns);
                }
            }
        }
    }
    out
}

/// `_core_segs_in_range`: core segments overlapping [lo, hi] (all when unscoped).
pub fn core_segs_in_range<'a>(
    t: &'a BtfTrace,
    core: &str,
    lo: Option<i64>,
    hi: Option<i64>,
) -> Vec<&'a TaskSegment> {
    let segs = match t.core_segs.get(core) {
        Some(s) => s,
        None => return vec![],
    };
    match (lo, hi) {
        (Some(lo), Some(hi)) if !segs.is_empty() => {
            let i0 = segs.partition_point(|s| s.start < lo).saturating_sub(1);
            let i1 = segs.partition_point(|s| s.start <= hi);
            segs[i0..i1.max(i0)].iter().collect()
        }
        _ => segs.iter().collect(),
    }
}

/// `_scheduling_stats`
pub fn scheduling_stats(t: &BtfTrace, lo: Option<i64>, hi: Option<i64>) -> (i64, Vec<i64>) {
    let mut ctx = 0;
    let mut gaps = Vec::new();
    for c in &t.core_names {
        let segs = core_segs_in_range(t, c, lo, hi);
        for w in segs.windows(2) {
            let (p, cur) = (w[0], w[1]);
            if let (Some(l), Some(h)) = (lo, hi) {
                if !(l <= cur.start && cur.start <= h) {
                    continue;
                }
            }
            ctx += 1;
            gaps.push((cur.start - p.end).max(0));
        }
    }
    (ctx, gaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Times no clock reaches are damage: such lines are skipped.
    #[test]
    fn impossible_times_are_skipped() {
        let line = |t: &str, ev: &str| format!("{t},Core_0,0,T,[0/0001]A,0,{ev},\n");
        let max = i64::MAX.to_string();
        let text = [line("1", "resume"), line(&max, "resume"), line("-0x7fffffffffffffff", "resume"), line("1700000000000000000", "preempt")].concat();
        let t = parse_btf_text(&text, &mut |_, _| {}).unwrap();
        assert_eq!((t.time_min, t.time_max), (1, 1_700_000_000_000_000_000));
        assert_eq!(t.meta["_skipped_lines"], "2");
    }

    fn trace(lines: &[String]) -> BtfTrace {
        let mut text = String::from("#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n400,Core_0,0,T,A[1],0,preempt,\n");
        lines.iter().for_each(|l| text += l);
        parse_btf_text(&text, &mut |_, _| {}).unwrap()
    }

    fn sti(at: i64, target: &str, note: &str) -> String {
        format!("{at},Core_0,0,STI,{target},0,trigger,{note}\n")
    }

    /// Events of one tick stay as in the file.
    #[test]
    fn intervals_without_a_gap() {
        let mut lines = vec![];
        for i in 0..3 {
            lines.push(sti(i * 100, "interval_start", "1 tid:1"));
            lines.push(sti((i + 1) * 100, "interval_stop", "1 tid:1"));
        }
        // Within one tick.
        lines.push(sti(350, "interval_start", "1 tid:1"));
        lines.push(sti(350, "interval_stop", "1 tid:1"));
        let spans: Vec<_> = trace(&lines).interval_instances.iter().map(|i| (i.start_ns, i.stop_ns)).collect();
        assert_eq!(spans, [(0, 100), (100, 200), (200, 300), (350, 350)]);
    }

    #[test]
    fn take_and_give_of_one_tick() {
        let events = [(10, "create"), (10, "give"), (50, "take"), (50, "give"), (60, "take"), (90, "give")];
        let t = trace(&events.map(|(at, what)| sti(at, "mutex", &format!("{what} 0x10"))));
        assert!(t.sync_issues.is_empty(), "{:?}", t.sync_issues);
        let holds: Vec<i64> = t.sync_objects[0].holds.iter().map(|h| h.stop_ns - h.start_ns).collect();
        assert_eq!(holds, [0, 30]);
    }

    fn parse(lines: &[String]) -> BtfTrace {
        parse_btf_text(&format!("#timeScale us\n{}\n", lines.join("\n")), &mut |_, _| {}).unwrap()
    }

    fn switch(at: i64, core: &str, task: &str, event: &str) -> String {
        format!("{at},{core},0,T,{task},0,{event},")
    }

    fn spans(t: &BtfTrace, task: &str) -> Vec<(i64, i64, String)> {
        let segs = t.seg_map_by_merge_key.get(&task_merge_key(task));
        segs.map(|v| v.iter().map(|s| (s.start, s.end, s.core.to_string())).collect()).unwrap_or_default()
    }

    /// The case of BTFViewer/tests/test_visible_parts.py.
    #[test]
    fn a_long_slice_after_a_short_one_stays_in_the_summaries() {
        let mut lines = vec![];
        let mut run = |start: i64, end: i64| {
            lines.push(switch(start, "Core_0", "W[1]", "resume"));
            lines.push(switch(end, "Core_0", "W[1]", "preempt"));
        };
        (0..6000).for_each(|i| run(i * 100, i * 100 + 50));
        // Interrupted right after its start, then a quarter of the trace long.
        run(600_000, 600_001);
        run(600_002, 800_000);
        let t = parse(&lines);
        let mk = task_merge_key("W[1]");
        for (name, segs, starts) in [
            ("task", &t.seg_lod_by_merge_key[&mk], &t.seg_lod_starts_by_merge_key[&mk]),
            ("task, small", &t.seg_lod_ultra_by_merge_key[&mk], &t.seg_lod_ultra_starts_by_merge_key[&mk]),
            ("core", &t.core_seg_lod["Core_0"], &t.core_seg_lod_starts["Core_0"]),
            ("core, small", &t.core_seg_lod_ultra["Core_0"], &t.core_seg_lod_ultra_starts["Core_0"]),
        ] {
            assert!(segs.len() < 6000, "{name}");
            assert!(segs.iter().any(|s| (s.start, s.end) == (600_002, 800_000)), "{name}");
            assert_eq!(&segs.iter().map(|s| s.start).collect::<Vec<_>>(), starts, "{name}");
            assert!(starts.is_sorted(), "{name}");
        }
    }

    /// The case of BTFViewer/tests/test_visible_parts.py.
    #[test]
    fn sti_events_of_logs_joined_core_by_core() {
        let mut lines = vec![switch(0, "Core_0", "W[1]", "resume"), switch(1000, "Core_0", "W[1]", "preempt")];
        for core in 0..2 {
            lines.extend((0..100).map(|i| format!("{},Core_{core},0,STI,mark,0,trigger,n{core}", i * 10 + core)));
        }
        // One tick: as in the file.
        lines.push("500,Core_0,0,STI,mark,0,trigger,last".into());
        let t = parse(&lines);
        let (events, starts) = (&t.sti_events_by_target["mark"], &t.sti_starts_by_target["mark"]);
        assert_eq!(events.len(), 201);
        assert!(starts.is_sorted());
        assert_eq!(&events.iter().map(|e| e.time).collect::<Vec<_>>(), starts);
        let of_tick: Vec<&str> = events.iter().filter(|e| e.time == 500).map(|e| &*e.note).collect();
        assert_eq!(of_tick, ["n0", "last"]);
    }

    /// The cases of BTFViewer/tests/test_same_tick_and_gaps.py.
    #[test]
    fn preempted_and_resumed_in_one_tick() {
        let t = parse(&[
            switch(0, "Core_0", "W[1]", "resume"),
            switch(100, "Core_0", "W[1]", "preempt"),
            switch(100, "Core_0", "Short[2]", "resume"),
            switch(100, "Core_0", "Short[2]", "preempt"),
            switch(100, "Core_0", "W[1]", "resume"),
            switch(900, "Core_0", "W[1]", "preempt"),
            switch(900, "Core_0", "IDLE0[3]", "resume"),
            switch(1000, "Core_0", "IDLE0[3]", "preempt"),
        ]);
        assert_eq!(spans(&t, "W[1]"), [(0, 100, "Core_0".to_string()), (100, 900, "Core_0".to_string())]);
        assert!(spans(&t, "Short[2]").is_empty());
        assert_eq!(t.core_util_pct["Core_0"].round(), 90.0);
        // Moved to another core; the two lines in either order.
        let (stop, go) = (switch(100, "Core_1", "W[1]", "preempt"), switch(100, "Core_0", "W[1]", "resume"));
        for (a, b) in [(&stop, &go), (&go, &stop)] {
            let t = parse(&[switch(0, "Core_1", "W[1]", "resume"), a.clone(), b.clone(), switch(300, "Core_0", "W[1]", "preempt")]);
            assert_eq!(spans(&t, "W[1]"), [(0, 100, "Core_1".to_string()), (100, 300, "Core_0".to_string())], "{a}");
        }
        // A run within one tick ends there.
        let t = parse(&[
            switch(0, "Core_0", "A[1]", "resume"),
            switch(100, "Core_0", "A[1]", "preempt"),
            switch(100, "Core_0", "B[2]", "resume"),
            switch(100, "Core_0", "B[2]", "preempt"),
            switch(200, "Core_0", "A[1]", "resume"),
            switch(400, "Core_0", "A[1]", "preempt"),
        ]);
        assert!(spans(&t, "B[2]").is_empty());
        assert_eq!(spans(&t, "A[1]"), [(0, 100, "Core_0".to_string()), (200, 400, "Core_0".to_string())]);
    }

    /// The cases of BTFViewer/tests/test_metric_validity.py.
    #[test]
    fn a_lock_taken_right_after_a_switch_is_the_new_tasks() {
        let sti = |at: i64, note: &str| format!("{at},Core_0,0,STI,mutex,0,trigger,{note} 0x10");
        let held = |lines: &[String], want: (&str, i64, i64)| {
            let t = parse(&[&[switch(0, "Core_0", "A[1]", "resume")], lines].concat());
            let holds: Vec<_> = t.sync_objects.values().flat_map(|o| &o.holds).collect();
            assert_eq!(holds.len(), 1);
            let h = holds[0];
            assert_eq!((h.holder_label.as_str(), h.start_ns, h.stop_ns, h.cross_task), (want.0, want.1, want.2, false));
            assert!(t.sync_issues.is_empty());
        };
        let (stop, go) = (switch(100, "Core_0", "A[1]", "preempt"), switch(100, "Core_0", "B[2]", "resume"));
        held(&[stop, go, sti(100, "take"), sti(200, "give"), switch(300, "Core_0", "B[2]", "preempt")], ("B[2]", 100, 200));
        // The switch on the other core, or after the lock, is not the point.
        held(
            &[
                sti(50, "take"),
                switch(100, "Core_1", "C[3]", "resume"),
                sti(100, "give"),
                switch(100, "A[1]", "B[2]", "resume"),
                switch(300, "Core_0", "B[2]", "preempt"),
                switch(300, "Core_1", "C[3]", "preempt"),
            ],
            ("A[1]", 50, 100),
        );
    }

    /// The case of BTFViewer/tests/test_metric_validity.py.
    #[test]
    fn a_boost_lasts_until_the_base_priority() {
        let create = |task: &str, pri: i64| format!("0,Core_0,0,T,{task},0,preempt,create pri:{pri}");
        let sti = |at: i64, note: &str| format!("{at},Core_0,0,STI,task,0,trigger,{note}");
        let t = parse(&[
            create("L[1]", 1),
            create("M[2]", 3),
            create("H[3]", 5),
            switch(10, "Core_0", "L[1]", "resume"),
            sti(100, "priority_inherit L[1] pri:3"),
            sti(200, "priority_inherit L[1] pri:5"),
            sti(300, "priority_disinherit L[1] pri:3"),
            sti(900, "priority_disinherit L[1] pri:1"),
            switch(1000, "Core_0", "L[1]", "preempt"),
        ]);
        let eps: Vec<_> = t.priority_episodes.iter().map(|e| (e.start_ns, e.stop_ns, e.peak_pri, e.truncated)).collect();
        assert_eq!(eps, [(100, 900, 5, false)]);
    }
}
