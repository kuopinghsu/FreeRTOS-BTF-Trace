//! `btf_slice.py`: cursor-range slice of a BTF text stream.
use crate::compare::pyfmt::strip;
use crate::io::read_trace_text;
use crate::names::{task_display_name, try_parse_btf_int};
use crate::BtfTrace;
use std::io::Write;
use std::path::Path;

fn join(lines: &[String]) -> String {
    let mut s = lines.join("\n");
    if !lines.is_empty() {
        s.push('\n');
    }
    s
}

/// `_filter_btf_lines` over a text stream with universal newlines.
fn filter_lines(text: &str, lo: i64, hi: i64) -> (Vec<String>, usize) {
    let mut out = vec![format!("#sliced {lo}-{hi}")];
    let mut kept = 0;
    // "\r\n" gives one empty piece, which is skipped like any blank line.
    for line in text.split(['\n', '\r']) {
        let s = strip(line);
        if s.is_empty() {
            continue;
        }
        if s.starts_with('#') {
            out.push(s.to_string());
            continue;
        }
        let parts: Vec<&str> = s.splitn(9, ',').collect();
        if parts.len() < 4 {
            continue;
        }
        if strip(parts[3]) == "C" {
            out.push(s.to_string());
            continue;
        }
        let Some(t) = try_parse_btf_int(strip(parts[0])) else {
            continue;
        };
        if lo <= t && t <= hi {
            out.push(s.to_string());
            kept += 1;
        }
    }
    (out, kept)
}

/// `filter_btf_text_to_range`: `#` meta, `C` lines and events in `[lo, hi]`.
pub fn filter_text(text: &str, lo: i64, hi: i64) -> (String, usize) {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let (lines, n) = filter_lines(text, lo, hi);
    (join(&lines), n)
}

/// `filter_btf_file_to_range`
pub fn filter_file(path: &str, lo: i64, hi: i64) -> Result<(String, usize), String> {
    Ok(filter_text(&read_trace_text(path)?, lo, hi))
}

/// `reconstruct_btf_slice`: best effort when the source text is unavailable.
pub fn reconstruct(t: &BtfTrace, lo: i64, hi: i64) -> (String, usize) {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let mut lines: Vec<String> = t.meta.iter().map(|(k, v)| format!("#{k} {v}")).collect();
    if !t.time_scale.is_empty() && !t.meta.contains_key("timeScale") {
        lines.push(format!("#timeScale {}", t.time_scale));
    }
    lines.push(format!("#sliced {lo}-{hi}"));
    let mut ev: Vec<(i64, String)> = Vec::new();
    let or = |s: &str, d: &str| if s.is_empty() { d.to_string() } else { s.to_string() };
    for seg in &t.segments {
        if seg.end < lo || seg.start > hi {
            continue;
        }
        let (a, b) = (seg.start.max(lo), seg.end.min(hi));
        if a >= b {
            continue;
        }
        let core = or(&seg.core, "Core_0");
        let raw: &str = t.task_repr.get(&*seg.task).map_or(&*seg.task, |s| s.as_str());
        let name = if raw.is_empty() { seg.task.to_string() } else { task_display_name(raw) };
        let name = or(&name, &seg.task).replace(',', " ");
        ev.push((a, format!("{a},{core},0,T,{name},0,resume,")));
        ev.push((b, format!("{b},{core},0,T,{name},0,preempt,")));
    }
    for e in t.sti_events.iter().filter(|e| lo <= e.time && e.time <= hi) {
        let core = or(&e.core, "Core_0");
        let note = e.note.replace('\n', " ");
        ev.push((e.time, format!("{},{core},0,STI,{},0,{},{note}", e.time, e.target, e.event)));
    }
    for &ts in t.tick_sti_times.iter().filter(|&&ts| lo <= ts && ts <= hi) {
        ev.push((ts, format!("{ts},Core_0,0,STI,TICK,0,trigger,")));
    }
    ev.sort();
    let n = ev.len();
    lines.extend(ev.into_iter().map(|e| e.1));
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
        let (t, n) = filter_text(src, 10, 5);
        assert_eq!(n, 2);
        assert_eq!(t, "#sliced 5-10\n#version 1\n5,Core_0,0,T,A,0,resume,\n0,Core_0,0,C,x,0,set_frequency,1\n0x0A,Core_0,0,T,A,0,preempt,\n");
    }
}
