//! `btf_slice.py`: cursor-range slice of a BTF text stream.
use crate::compare::pyfmt::strip;
use crate::io::read_trace_text;
use crate::model::{StiEvent, TaskSegment};
use crate::names::{is_core_entity, parse_task_name, try_parse_btf_int};
use crate::BtfTrace;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

fn join(lines: &[String]) -> String {
    let mut s = lines.join("\n");
    if !lines.is_empty() {
        s.push('\n');
    }
    s
}

/// `_filter_btf_lines` over a text stream with universal newlines: the header
/// with the earlier task creations (their times are not part of what is
/// drawn), the events in `[lo, hi]`, and the tasks that their resumes name
/// instead of a core.
fn filter_lines(text: &str, lo: i64, hi: i64) -> (Vec<String>, Vec<String>, HashSet<String>) {
    let mut head = vec![format!("#sliced {lo}-{hi}")];
    let mut events = Vec::new();
    let mut sources = HashSet::new();
    // "\r\n" gives one empty piece, which is skipped like any blank line.
    for line in text.split(['\n', '\r']) {
        let s = strip(line);
        if s.is_empty() {
            continue;
        }
        if let Some(meta) = s.strip_prefix('#') {
            // Without the range of an earlier slice.
            if meta.split_whitespace().next() != Some("sliced") {
                head.push(s.to_string());
            }
            continue;
        }
        let parts: Vec<&str> = s.splitn(9, ',').collect();
        if parts.len() < 4 {
            continue;
        }
        let kind = strip(parts[3]);
        if kind == "C" {
            head.push(s.to_string());
            continue;
        }
        let Some(t) = try_parse_btf_int(strip(parts[0])) else {
            continue;
        };
        if lo <= t && t <= hi {
            events.push(s.to_string());
            if kind == "T" && parts.get(6).is_some_and(|e| strip(e) == "resume") {
                let source = strip(parts[1]);
                // A name like [1/5]Task has the core.
                if !is_core_entity(source) && parse_task_name(source).0.is_none() {
                    sources.insert(source.to_string());
                }
            }
        } else if t < lo && kind == "T" {
            let note = strip(parts.get(7).copied().unwrap_or("")).to_lowercase();
            if note.starts_with("create") || note.starts_with("task_create") {
                head.push(s.to_string());
            }
        }
    }
    (head, events, sources)
}

/// `_core_lines`: lines that tell the core of tasks that stopped before the
/// slice.
///
/// A resume can name the task that ran before instead of the core. For the
/// first one of a core that task has no other line in the slice.
fn core_lines(t: &BtfTrace, lo: i64, sources: &HashSet<String>) -> Vec<String> {
    if sources.is_empty() {
        return Vec::new();
    }
    let mut last: Vec<&TaskSegment> = Vec::new();
    let mut place: HashMap<&str, usize> = HashMap::new();
    for seg in t.segments.iter().filter(|s| s.end <= lo && sources.contains(&*s.task)) {
        let i = *place.entry(&seg.task).or_insert(last.len());
        if i == last.len() {
            last.push(seg);
        } else if (seg.end, seg.start) >= (last[i].end, last[i].start) {
            last[i] = seg;
        }
    }
    last.iter().map(|s| format!("{},{},0,T,{},0,preempt,", s.end.min(lo.saturating_sub(1)), s.core, s.task)).collect()
}

/// `_edge_lines`: events for the tasks that run at the edges, which the lines
/// between `lo` and `hi` alone do not tell.
fn edge_lines(t: &BtfTrace, lo: i64, hi: i64) -> (Vec<String>, Vec<String>) {
    let at = |at: i64, event: &str| {
        let across = t.segments.iter().filter(|s| lo < hi && s.start < at && at < s.end);
        across.map(|s| format!("{at},{},0,T,{},0,{event},", s.core, s.task)).collect()
    };
    (at(lo, "resume"), at(hi, "preempt"))
}

/// `filter_btf_text_to_range`: `#` meta, `C` lines and events in `[lo, hi]`.
/// With `trace`, the same trace parsed, the tasks that run across `lo` or `hi`
/// start or stop there.
pub fn filter_text(text: &str, lo: i64, hi: i64, trace: Option<&BtfTrace>) -> (String, usize) {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let (mut lines, events, sources) = filter_lines(text, lo, hi);
    let (starts, stops) = trace.map(|t| edge_lines(t, lo, hi)).unwrap_or_default();
    let kept = starts.len() + events.len() + stops.len();
    lines.extend(trace.map(|t| core_lines(t, lo, &sources)).unwrap_or_default());
    lines.extend(starts.into_iter().chain(events).chain(stops));
    (join(&lines), kept)
}

/// `filter_btf_file_to_range`
pub fn filter_file(path: &str, lo: i64, hi: i64, trace: Option<&BtfTrace>) -> Result<(String, usize), String> {
    Ok(filter_text(&read_trace_text(path)?, lo, hi, trace))
}

/// `reconstruct_btf_slice`: best effort when the source text is unavailable.
pub fn reconstruct(t: &BtfTrace, lo: i64, hi: i64) -> (String, usize) {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let mut lines: Vec<String> =
        t.meta.iter().filter(|(k, _)| *k != "sliced").map(|(k, v)| format!("#{k} {v}")).collect();
    if !t.time_scale.is_empty() && !t.meta.contains_key("timeScale") {
        lines.push(format!("#timeScale {}", t.time_scale));
    }
    lines.push(format!("#sliced {lo}-{hi}"));
    // (time, place, rank, line): within a tick, tasks stop before others start,
    // and everything else keeps its order, on which locks and intervals depend.
    // The switches of a core come first, or after the locks that the task that
    // ran before took or gave in this tick.
    let core_of = |s: &str| if s.is_empty() { "Core_0".to_string() } else { s.to_string() };
    let sti: Vec<&StiEvent> = t.sti_events.iter().filter(|e| lo <= e.time && e.time <= hi).collect();
    let mut switch_place: HashMap<(i64, String), usize> = HashMap::new();
    let mut switched: HashSet<(i64, String)> = HashSet::new();
    for (i, e) in sti.iter().enumerate().filter(|(_, e)| matches!(&*e.target, "mutex" | "sem" | "queue")) {
        let at = (e.time, core_of(&e.core));
        if switched.contains(&at) {
            continue;
        }
        if e.runner.is_empty() {
            switch_place.insert(at, 2 * i + 3);
        } else {
            switch_place.entry(at.clone()).or_insert(2 * i + 1);
            switched.insert(at);
        }
    }
    let place = |at: i64, core: &str| switch_place.get(&(at, core.to_string())).copied().unwrap_or(0);
    let mut ev: Vec<(i64, usize, u8, String)> = Vec::new();
    let mut resumed: HashSet<(i64, String)> = HashSet::new();
    let mut stops: Vec<(i64, String, String)> = Vec::new();
    for seg in &t.segments {
        if seg.end < lo || seg.start > hi {
            continue;
        }
        let (a, b) = (seg.start.max(lo), seg.end.min(hi));
        if a >= b {
            continue;
        }
        let core = core_of(&seg.core);
        let name = seg.task.replace(',', " ");
        ev.push((a, place(a, &core), 1, format!("{a},{core},0,T,{name},0,resume,")));
        resumed.insert((a, name.clone()));
        stops.push((b, core, name));
    }
    for (b, core, name) in stops {
        // A task that goes on in the same tick, maybe on another core, only
        // resumes there: a preempt would end its new slice.
        let line = format!("{b},{core},0,T,{name},0,preempt,");
        if !resumed.contains(&(b, name)) {
            ev.push((b, place(b, &core), 0, line));
        }
    }
    for (i, e) in sti.iter().enumerate() {
        let core = core_of(&e.core);
        let note = e.note.replace('\n', " ");
        ev.push((e.time, 2 * i + 2, 0, format!("{},{core},0,STI,{},0,{},{note}", e.time, e.target, e.event)));
    }
    for &ts in t.tick_sti_times.iter().filter(|&&ts| lo <= ts && ts <= hi) {
        ev.push((ts, 2 * sti.len() + 2, 0, format!("{ts},Core_0,0,STI,TICK,0,trigger,")));
    }
    ev.sort_by_key(|e| (e.0, e.1, e.2));
    let n = ev.len();
    lines.extend(ev.into_iter().map(|e| e.3));
    (join(&lines), n)
}

/// `write_btf_text`: UTF-8; `.gz` destinations are gzip-compressed.
pub fn write_text(text: &str, dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    if dest.to_string_lossy().to_lowercase().ends_with(".gz") {
        let f = std::fs::File::create(dest)?;
        let mut gz = flate2::write::GzEncoder::new(f, flate2::Compression::best());
        gz.write_all(text.as_bytes())?;
        gz.finish()?;
        return Ok(());
    }
    std::fs::write(dest, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_meta_frequency_and_range() {
        let src = "#version 1\r\n5,Core_0,0,T,A,0,resume,\r\n\r\n0,Core_0,0,C,x,0,set_frequency,1\nbad\n0x0A,Core_0,0,T,A,0,preempt,\n11,Core_0,0,T,B,0,resume,\n";
        let (t, n) = filter_text(src, 10, 5, None);
        assert_eq!(n, 2);
        assert_eq!(t, "#sliced 5-10\n#version 1\n0,Core_0,0,C,x,0,set_frequency,1\n5,Core_0,0,T,A,0,resume,\n0x0A,Core_0,0,T,A,0,preempt,\n");
    }

    /// The part of `segments` between `lo` and `hi`, as text.
    fn part(t: &BtfTrace, lo: i64, hi: i64) -> Vec<String> {
        let mut out: Vec<String> = t
            .segments
            .iter()
            .filter(|s| s.start.max(lo) < s.end.min(hi))
            .map(|s| format!("{} {} {}-{}", s.core, s.task, s.start.max(lo), s.end.min(hi)))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn tasks_running_at_the_edges_stay() {
        let src = "#timeScale us\n0,Core_0,0,T,A[1],0,preempt,create pri:3\n0,Core_0,0,T,B[2],0,preempt,create pri:4\n\
                   10,Core_0,0,T,A[1],0,resume,\n1000,A[1],0,T,B[2],0,resume,\n1100,B[2],0,T,A[1],0,resume,\n2000,Core_0,0,T,A[1],0,preempt,\n";
        let parse = |s: &str| crate::parser::parse_btf_text(s, &mut |_, _| {}).unwrap();
        let whole = parse(src);
        for (lo, hi) in [(500, 1500), (1000, 1100), (200, 300), (1050, 2000), (10, 1050)] {
            let (text, _) = filter_text(src, lo, hi, Some(&whole));
            let t = parse(&text);
            assert_eq!(part(&t, lo, hi), part(&whole, lo, hi), "{lo}-{hi}\n{text}");
            assert_eq!((t.time_min, t.time_max), (lo, hi), "{text}");
            assert_eq!(t.task_base_priority.get("B[2]"), whole.task_base_priority.get("B[2]"));
        }
    }

    fn parse(text: &str) -> BtfTrace {
        crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap()
    }

    #[test]
    fn the_core_is_known_when_a_resume_names_the_task_before() {
        let src = "#timeScale us\n0,Core_0,0,T,IDLE0,0,resume,\n0,Core_1,0,T,IDLE1,0,resume,\n\
                   100,IDLE1,0,T,Worker[5],0,resume,\n200,Worker[5],0,T,IDLE1,0,resume,\n\
                   300,IDLE0,0,T,Motor[6],0,resume,\n400,Motor[6],0,T,IDLE0,0,resume,\n";
        let whole = parse(src);
        for lo in [100, 101, 200, 300] {
            let text = filter_text(src, lo, 350, Some(&whole)).0;
            let t = parse(&text);
            assert_eq!(part(&t, 0, 1000), part(&whole, lo, 350), "{lo}\n{text}");
            assert_eq!((t.time_min, t.time_max), (lo, 350), "{text}");
        }
        assert!(filter_text(src, 100, 350, Some(&whole)).0.contains("\n99,Core_1,0,T,IDLE1,0,preempt,\n"));
        // Lines that name the core need no help.
        let named = src.replace("IDLE1,0,T,Worker", "Core_1,0,T,Worker").replace("Worker[5],0,T", "Core_1,0,T");
        let text = filter_text(&named, 100, 150, Some(&whole)).0;
        assert!(!text.split("150,").next().unwrap().contains(",preempt,"), "{text}");
    }

    #[test]
    fn a_slice_keeps_its_range_when_nothing_runs_at_the_edges() {
        let mut src = String::from("#timeScale us\n");
        for k in 0..10 {
            let (a, b) = (k * 1000, k * 1000 + 100);
            src += &format!("{a},Core_0,0,T,Ctl[3],0,resume,\n{b},Core_0,0,T,Ctl[3],0,preempt,\n");
        }
        let span = |t: &BtfTrace| (t.time_min, t.time_max);
        let whole = parse(&src);
        assert_eq!(span(&whole), (0, 9100));
        let text = filter_text(&src, 500, 1500, Some(&whole)).0;
        let slice = parse(&text);
        assert_eq!(span(&slice), (500, 1500));
        assert_eq!(slice.core_util_pct["Core_0"], 10.0);
        assert_eq!(span(&parse(&reconstruct(&whole, 500, 1500).0)), (500, 1500));
        // A slice of a slice has the inner range, also one written before with both.
        for inner in [filter_text(&text, 800, 1200, Some(&slice)).0, reconstruct(&slice, 800, 1200).0] {
            assert_eq!(inner.matches("#sliced").count(), 1, "{inner}");
            assert_eq!(span(&parse(&inner)), (800, 1200), "{inner}");
        }
        let both = "#sliced 800-1200\n#sliced 500-1500\n#timeScale us\n\
                    1000,Core_0,0,T,Ctl[3],0,resume,\n1100,Core_0,0,T,Ctl[3],0,preempt,\n";
        assert_eq!(span(&parse(both)), (800, 1200));
        assert_eq!(span(&parse("#sliced 800-1200\n")), (800, 1200));
    }

    #[test]
    fn a_wrong_range_in_the_header_hides_nothing() {
        let body = "100,Core_0,0,T,A[1],0,resume,\n200,Core_0,0,T,A[1],0,preempt,\n";
        for (value, want) in [
            ("150-160", (100, 200)),
            ("160-150", (100, 200)),
            ("x", (100, 200)),
            ("0-9999999999999999999", (100, 200)),
            ("-5-250", (-5, 250)),
        ] {
            let t = parse(&format!("#sliced {value}\n{body}"));
            assert_eq!((t.time_min, t.time_max), want, "{value}");
        }
    }

    #[test]
    fn reconstruct_keeps_the_order_within_a_tick() {
        let whole = parse(
            "#timeScale us\n10,Core_0,0,T,A[1],0,resume,\n10,Core_1,0,T,B[2],0,resume,\n\
             100,Core_0,0,STI,mutex,0,trigger,take 0x10\n100,Core_0,0,STI,mutex,0,trigger,give 0x10\n\
             150,Core_0,0,STI,interval_start,0,trigger,x tid:1\n160,Core_0,0,STI,interval_stop,0,trigger,x tid:1\n\
             160,Core_0,0,STI,interval_start,0,trigger,x tid:1\n170,Core_0,0,STI,interval_stop,0,trigger,x tid:1\n\
             500,A[1],0,T,[0/3]IDLE,0,resume,\n500,B[2],0,T,A[1],0,resume,\n900,A[1],0,T,[1/4]IDLE,0,resume,\n\
             1000,Core_0,0,T,[0/3]IDLE,0,preempt,\n1000,Core_1,0,T,[1/4]IDLE,0,preempt,\n",
        );
        let content = |t: &BtfTrace| {
            let spans: Vec<_> = t.interval_instances.iter().map(|i| (i.start_ns, i.stop_ns)).collect();
            (part(t, 0, 1000), spans, t.sync_issues.len())
        };
        let want = content(&whole);
        assert_eq!((&want.1[..], want.2), (&[(150, 160), (160, 170)][..], 0));
        assert!(want.0.contains(&"Core_1 A[1] 500-900".to_string()), "{want:?}");
        let text = reconstruct(&whole, 10, 1000).0;
        assert_eq!(content(&parse(&text)), want, "{text}");
        // A run that touches the task's one before.
        let whole = parse(
            "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n100,Core_0,0,T,A[1],0,resume,\n\
             200,Core_0,0,T,A[1],0,preempt,\n200,Core_0,0,T,IDLE,0,resume,\n300,Core_0,0,T,IDLE,0,preempt,\n",
        );
        let again = parse(&reconstruct(&whole, 0, 300).0);
        assert_eq!(again.segments.iter().filter(|s| &*s.task == "A[1]").map(|s| s.dur()).sum::<i64>(), 200);
    }

    #[test]
    fn reconstruct_keeps_who_took_a_lock_in_the_tick_of_a_switch() {
        let whole = parse(
            "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n50,Core_0,0,STI,mutex,0,trigger,take 0x10\n\
             100,Core_0,0,STI,mutex,0,trigger,give 0x10\n100,Core_0,0,T,A[1],0,preempt,\n\
             100,Core_0,0,T,B[2],0,resume,\n100,Core_0,0,STI,mutex,0,trigger,take 0x10\n\
             200,Core_0,0,STI,mutex,0,trigger,give 0x10\n300,Core_0,0,T,B[2],0,preempt,\n",
        );
        for t in [&whole, &parse(&reconstruct(&whole, 0, 300).0)] {
            let holds: Vec<_> = t.sync_objects["mutex:0x10"]
                .holds
                .iter()
                .map(|h| (h.holder_label.as_str(), h.start_ns, h.stop_ns))
                .collect();
            assert_eq!(holds, [("A[1]", 50, 100), ("B[2]", 100, 200)]);
            assert!(t.sync_issues.is_empty());
        }
    }
}
