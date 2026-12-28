//! What is kept of a trace when it is closed or the app quits: bookmarks,
//! annotations and measurements in `[trace_state]` (`_persist_trace_state`), zoom, cursors and
//! Legend filters in `[tab_view]` (`mvvm/tab_viewport.py`). The keys and the
//! JSON are Python's.
//!
//! One thing differs: a trace with nothing to remember takes no entry, so that
//! it pushes out no other's.

use crate::app::BtfApp;
use crate::doc::{Doc, Mark};
use crate::export_host::{as_int, py_true};
use crate::staged_traces::is_staged;
use crate::measure::Measurement;
use crate::settings::{trace_key, Rc};
use btf_core::ai::pyjson::{dumps, Opts};
use serde_json::{json, Value};

const MARKS: &str = "trace_state";
const VIEW: &str = "tab_view";
/// How many traces each section keeps.
const MARKS_KEPT: usize = 8;
const VIEWS_KEPT: usize = 16;

/// Bookmarks, annotations, measurements and the next id.
pub type Marks = (Vec<Mark>, Vec<Mark>, Vec<Measurement>, u64);

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn marks_json(d: &Doc) -> Option<String> {
    if d.bookmarks.is_empty() && d.annotations.is_empty() && d.measurements.is_empty() {
        return None;
    }
    let rows = |marks: &[Mark], text: &str| marks.iter().map(|m| json!({"id": m.id, "ns": m.ns, text: m.label})).collect::<Vec<_>>();
    let measurements: Vec<Value> = d.measurements.iter().map(Measurement::to_mark).collect();
    let v = json!({"next_id": d.next_mark_id, "bookmarks": rows(&d.bookmarks, "label"), "annotations": rows(&d.annotations, "note"), "measurements": measurements});
    Some(dumps(&v, Opts::DEFAULT))
}

/// `_load_trace_state`
fn read_marks(raw: &str, time_max: i64) -> Marks {
    let v: Value = serde_json::from_str(raw).unwrap_or_default();
    let mut last = 0;
    let mut rows = |k: &str, text: &str, bookmark: bool| {
        let mut out = vec![];
        for e in list(&v, k) {
            let Some(ns) = as_int(e.get("ns")) else { continue };
            let id = as_int(e.get("id")).filter(|i| *i > 0).map_or(last + 1, |i| i as u64);
            last = last.max(id);
            let label = e.get(text).and_then(Value::as_str).unwrap_or_default().trim().to_string();
            out.push(Mark { id, ns: ns.min(time_max).max(0), label, bookmark });
        }
        out.sort_by_key(|m: &Mark| m.ns);
        out
    };
    let (b, a) = (rows("bookmarks", "label", true), rows("annotations", "note", false));
    let mut ms = vec![];
    for e in list(&v, "measurements") {
        if let Some(m) = Measurement::from_mark(e, last + 1) {
            last = last.max(m.id);
            ms.push(m);
        }
    }
    ms.sort_by_key(|m| m.ns);
    (b, a, ms, (last + 1).max(as_int(v.get("next_id")).unwrap_or(0).max(0) as u64))
}

/// `viewport_to_json`
fn view_json(d: &Doc) -> Option<String> {
    // The inspector's spotlight is never saved.
    let migrated = d.migrated_only && d.heatmap_filter.is_none();
    if d.fit_mode && d.cursors.is_empty() && d.legend_filter.trim().is_empty() && !migrated && d.core_filter.is_empty() {
        return None;
    }
    let mut cores: Vec<&String> = d.core_filter.iter().collect();
    cores.sort();
    let mut v = json!({
        "fit_mode": d.fit_mode,
        "zoom": if d.fit_mode { -1.0 } else { d.tpp },
        "cursors": d.cursors,
        "filters": {
            "taskFilterText": d.legend_filter,
            "migratedOnlyFilter": migrated,
            "taskFilterKeys": null,
            "heatmapFilterLabel": null,
            "coreFilterKeys": if cores.is_empty() { Value::Null } else { json!(cores) },
        },
    });
    if !d.fit_mode {
        v["start"] = json!(d.t0);
    }
    Some(dumps(&v, Opts::DEFAULT))
}

/// `apply_viewport`; the first frame fits it into the window.
fn apply_view(d: &mut Doc, raw: &str, max_cursors: usize) {
    let v: Value = serde_json::from_str(raw).unwrap_or_default();
    if !v.is_object() {
        return;
    }
    let zoom = v.get("zoom").and_then(Value::as_f64).filter(|z| *z > 0.0);
    if let (Some(tpp), false) = (zoom, v.get("fit_mode").is_none_or(btf_core::ai::truthy)) {
        d.fit_mode = false;
        d.tpp = tpp;
        d.t0 = v.get("start").and_then(Value::as_f64).unwrap_or(d.trace.time_min as f64);
    }
    let cursors: Vec<i64> = list(&v, "cursors").iter().filter_map(|c| as_int(Some(c))).collect();
    d.cursors = cursors[cursors.len().saturating_sub(max_cursors)..].to_vec();
    if let Some(f) = v.get("filters") {
        d.legend_filter = f.get("taskFilterText").and_then(Value::as_str).unwrap_or_default().into();
        d.migrated_only = py_true(f.get("migratedOnlyFilter"));
        d.core_filter = list(f, "coreFilterKeys").iter().filter_map(|c| c.as_str().map(String::from)).collect();
    }
}

fn store(rc: &mut Rc, section: &str, d: &Doc, json: Option<String>, keep: usize) {
    if is_staged(&d.path) {
        return; // a package's trace sits in a temporary folder
    }
    let key = trace_key(&d.path);
    match json {
        Some(j) => rc.set_newest(section, &key, j),
        None => rc.remove(section, &key),
    }
    rc.prune_section(section, keep);
}

/// Gives a trace that was just opened its marks and its view back.
pub(crate) fn recall(d: &mut Doc, rc: &mut Rc, max_cursors: usize) {
    let key = trace_key(&d.path);
    // Another window may have saved some since.
    rc.refresh(MARKS, &key);
    rc.refresh(VIEW, &key);
    let marks = read_marks(&rc.get(MARKS, &key), d.trace.time_max);
    d.marks_saved = marks.clone();
    (d.bookmarks, d.annotations, d.measurements, d.next_mark_id) = marks;
    apply_view(d, &rc.get(VIEW, &key), max_cursors);
    // In use again: the last ones to go.
    rc.touch(MARKS, &key);
    rc.touch(VIEW, &key);
}

impl BtfApp {
    /// Marks are written as soon as they change, so that nothing is lost
    /// when the app does not get to quit; not for each step of a drag or each
    /// letter, and not those a demo sets for a while.
    pub(crate) fn save_changed_marks(&mut self, ctx: &egui::Context) {
        if self.demo.running() || ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        if self.save_marks() {
            self.rc.flush();
        }
    }

    fn save_marks(&mut self) -> bool {
        let mut any = false;
        for t in &mut self.tabs {
            let d = &mut t.doc;
            let s = &d.marks_saved;
            if s.0 == d.bookmarks && s.1 == d.annotations && s.2 == d.measurements && s.3 == d.next_mark_id {
                continue;
            }
            store(&mut self.rc, MARKS, d, marks_json(d), MARKS_KEPT);
            d.marks_saved = (d.bookmarks.clone(), d.annotations.clone(), d.measurements.clone(), d.next_mark_id);
            any = true;
        }
        any
    }

    /// Everything that is kept of the open traces.
    pub(crate) fn remember_tabs(&mut self) {
        if self.demo.running() {
            return;
        }
        self.save_marks();
        for t in &self.tabs {
            store(&mut self.rc, VIEW, &t.doc, view_json(&t.doc), VIEWS_KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_as_python_reads_them() {
        let raw = r#"{"next_id": 4, "bookmarks": [{"id": 0, "ns": "70", "label": " b "}, {"ns": "x"}, {"id": 1, "ns": -5}], "annotations": [{"id": 9, "ns": 900, "note": "gr\u00f6\u00dfe"}], "measurements": [{"id": 12, "ns": 50, "end": 20, "label": "m", "type": "measurement", "row": "task:x"}, {"ns": 5}]}"#;
        let (b, a, m, next) = read_marks(raw, 100);
        let rows = |m: &[Mark]| m.iter().map(|m| (m.id, m.ns, m.label.clone(), m.bookmark)).collect::<Vec<_>>();
        assert_eq!(rows(&b), [(1, 0, "".into(), true), (1, 70, "b".into(), true)]);
        assert_eq!(rows(&a), [(9, 100, "größe".into(), false)]);
        assert_eq!(m, [Measurement { id: 12, ns: 20, end: 50, label: "m".into(), row: "task:x".into() }]);
        assert_eq!(next, 13, "never an id in use");
        for bad in ["", "[]", "{", "null", r#"{"bookmarks": 3}"#] {
            assert_eq!(read_marks(bad, 100), (vec![], vec![], vec![], 1), "{bad}");
        }
    }

    /// The trace opened or changed longest ago is the one to go.
    #[test]
    fn the_oldest_goes_first() {
        let mut rc = Rc::load();
        for k in ["a", "b", "c"] {
            rc.set_newest(MARKS, k, k);
        }
        rc.touch(MARKS, "a");
        rc.touch(MARKS, "none");
        rc.set_newest(MARKS, "b", "new");
        rc.prune_section(MARKS, 2);
        assert_eq!(rc.section(MARKS).keys().collect::<Vec<_>>(), ["a", "b"]);
        rc.remove(MARKS, "a");
        assert_eq!(rc.section(MARKS).len(), 1);
    }
}
