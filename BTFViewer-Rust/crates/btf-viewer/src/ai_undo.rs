//! "Undo" on the AI Assistant's applied actions (`_ai_capture_gui_snapshot`,
//! `_ai_restore_gui_snapshot`): the window as it was before an answer's first
//! action. The cursors and marks the user set since stay.

use crate::app::BtfApp;
use crate::doc::{Doc, Mark, SegKey};
use crate::measure::Measurement;
use btf_core::BtfTrace;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub struct GuiUndo {
    /// The batches of the answer.
    pub batches: Vec<String>,
    kept: Vec<Kept>,
}

/// One of the traces the answer acted on.
struct Kept {
    trace: Weak<BtfTrace>,
    snap: Snap,
    /// Before and after each batch.
    steps: Vec<(Marks, Marks)>,
}

#[derive(Clone)]
struct Marks {
    cursors: Vec<i64>,
    bookmarks: Vec<Mark>,
    annotations: Vec<Mark>,
    measurements: Vec<Measurement>,
}

impl Marks {
    fn of(d: &Doc) -> Self {
        Marks { cursors: d.cursors.clone(), bookmarks: d.bookmarks.clone(), annotations: d.annotations.clone(), measurements: d.measurements.clone() }
    }
}

/// `take_back`: `now` without what an answer did to it, from the same list
/// before and after each of its batches. What the user changed in between or
/// later stays.
fn take_back<T: Clone + PartialEq>(now: &[T], steps: &[(Marks, Marks)], list: impl Fn(&Marks) -> &Vec<T>) -> Vec<T> {
    let mut now = now.to_vec();
    for (before, after) in steps.iter().rev() {
        let (before, after) = (list(before), list(after));
        if before != after {
            let back = before.iter().filter(|x| now.contains(x) || !after.contains(x));
            let own = now.iter().filter(|x| !before.contains(x) && !after.contains(x));
            now = back.chain(own).cloned().collect();
        }
    }
    now
}

struct Snap {
    next_mark_id: u64,
    core_view: bool,
    vertical: bool,
    fit_mode: bool,
    tpp: f64,
    t0: f64,
    scroll_y: f32,
    locked_task: Option<String>,
    locked_segment: Option<SegKey>,
    expanded_cores: HashSet<String>,
    cpu_collapsed: HashSet<String>,
    legend_filter: String,
    migrated_only: bool,
    core_filter: HashSet<String>,
    heatmap_filter: Option<(HashSet<String>, String)>,
    limit_to_cursors: bool,
    inspector: bool,
}

impl Snap {
    fn take(app: &BtfApp, d: &Doc) -> Self {
        Snap {
            next_mark_id: d.next_mark_id,
            core_view: d.core_view,
            vertical: d.vertical,
            fit_mode: d.fit_mode,
            tpp: d.tpp,
            t0: d.t0,
            scroll_y: d.scroll_y,
            locked_task: d.locked_task.clone(),
            locked_segment: d.locked_segment.clone(),
            expanded_cores: d.expanded_cores.clone(),
            cpu_collapsed: d.cpu_collapsed.clone(),
            legend_filter: d.legend_filter.clone(),
            migrated_only: d.migrated_only,
            core_filter: d.core_filter.clone(),
            heatmap_filter: d.heatmap_filter.clone(),
            limit_to_cursors: app.limit_to_cursors,
            inspector: app.inspector.open,
        }
    }
}

impl GuiUndo {
    /// Before a batch acts on the active tab.
    pub fn before(&mut self, app: &BtfApp, batch: &str) {
        let Some(d) = app.doc() else { return };
        self.batches.push(batch.to_string());
        let i = self.kept.iter().position(|k| k.is(d)).unwrap_or_else(|| {
            self.kept.push(Kept { trace: Arc::downgrade(&d.trace), snap: Snap::take(app, d), steps: vec![] });
            self.kept.len() - 1
        });
        self.kept[i].steps.push((Marks::of(d), Marks::of(d)));
    }

    /// The batch is done.
    pub fn after(&mut self, app: &BtfApp) {
        let Some(d) = app.doc() else { return };
        if let Some(step) = self.kept.iter_mut().find(|k| k.is(d)).and_then(|k| k.steps.last_mut()) {
            step.1 = Marks::of(d);
        }
    }

    /// Whether a trace the answer acted on is still open.
    pub fn open(&self, app: &BtfApp) -> bool {
        self.kept.iter().any(|k| k.tab(app).is_some())
    }

    pub fn restore(self, app: &mut BtfApp) {
        for k in self.kept.into_iter().rev() {
            k.restore(app);
        }
    }
}

impl Kept {
    fn is(&self, d: &Doc) -> bool {
        std::ptr::eq(Arc::as_ptr(&d.trace), self.trace.as_ptr())
    }

    fn tab(&self, app: &BtfApp) -> Option<usize> {
        app.tabs.iter().position(|t| self.is(&t.doc))
    }

    fn restore(self, app: &mut BtfApp) {
        let Some(tab) = self.tab(app) else { return };
        let max = app.cfg.max_cursors;
        let s = self.snap;
        if app.inspector.open && !s.inspector {
            app.inspector.open = false;
        }
        // Edit ▸ Undo brings back what was there until now.
        app.tabs[tab].doc.push_undo();
        app.set_view_mode(s.core_view);
        if app.vertical() != s.vertical {
            app.set_vertical(s.vertical);
        }
        app.limit_to_cursors = s.limit_to_cursors;
        app.active = tab;
        let d: &mut Doc = &mut app.tabs[tab].doc;
        // The oldest cursors go when there are too many, as when placing one.
        let cursors = take_back(&d.cursors, &self.steps, |m| &m.cursors);
        d.cursors = cursors[cursors.len().saturating_sub(max)..].to_vec();
        d.bookmarks = take_back(&d.bookmarks, &self.steps, |m| &m.bookmarks);
        d.annotations = take_back(&d.annotations, &self.steps, |m| &m.annotations);
        d.bookmarks.sort_by_key(|m| m.ns);
        d.annotations.sort_by_key(|m| m.ns);
        d.measurements = take_back(&d.measurements, &self.steps, |m| &m.measurements);
        d.measurements.sort_by_key(|m| m.ns);
        let next = d.bookmarks.iter().chain(&d.annotations).map(|m| m.id + 1).chain(d.measurements.iter().map(|m| m.id + 1)).max();
        d.next_mark_id = s.next_mark_id.max(next.unwrap_or(1));
        d.locked_task = s.locked_task;
        d.locked_segment = s.locked_segment;
        d.expanded_cores = s.expanded_cores;
        d.cpu_collapsed = s.cpu_collapsed;
        d.legend_filter = s.legend_filter;
        d.migrated_only = s.migrated_only;
        d.core_filter = s.core_filter;
        d.heatmap_filter = s.heatmap_filter;
        d.pending_view = None;
        d.reveal = None;
        d.fit_mode = s.fit_mode;
        if d.fit_mode {
            d.update_fit();
        } else {
            d.tpp = s.tpp;
            d.t0 = s.t0;
        }
        d.scroll_y = s.scroll_y;
        d.clamp_view();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `test_take_back` in Python.
    #[test]
    fn take_back_keeps_what_the_user_changed() {
        let check = |now: &[i64], steps: &[(&[i64], &[i64])], want: &[i64]| {
            let marks = |c: &[i64]| Marks { cursors: c.to_vec(), bookmarks: vec![], annotations: vec![], measurements: vec![] };
            let steps: Vec<_> = steps.iter().map(|(b, a)| (marks(b), marks(a))).collect();
            assert_eq!(take_back(now, &steps, |m| &m.cursors), want, "{now:?}");
        };
        // Nothing changed since, by the answer or by the user.
        check(&[8, 9], &[(&[1, 2], &[8, 9])], &[1, 2]);
        check(&[3], &[(&[1], &[1])], &[3]);
        // Added, moved and deleted since.
        check(&[8, 9, 5], &[(&[1, 2], &[8, 9])], &[1, 2, 5]);
        check(&[8, 7], &[(&[1, 2], &[8, 9])], &[1, 2, 7]);
        check(&[1, 8], &[(&[1, 2], &[1, 2, 8])], &[1]);
        // Between two batches, too.
        check(&[8, 5, 9, 6], &[(&[1], &[8]), (&[8, 5], &[8, 5, 9])], &[1, 5, 6]);
    }
}
