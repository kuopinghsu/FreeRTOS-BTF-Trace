//! Measurements: the time between two points, kept on the timeline as a double
//! arrow (Ctrl+drag). The same rules as `scene.py`, "Ctrl+drag measurements".

use crate::doc::{Doc, Reveal, RevealHow};
use crate::export_host::as_int;
use crate::timeline::{Row, RowKind};
use btf_core::names::task_merge_key;
use btf_core::BtfTrace;
use egui::{Color32, Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Amber: unlike the cursors and the other marks.
pub const COLOR: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);

/// `TraceMeasurement`
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub id: u64,
    pub ns: i64,
    /// Never before `ns`.
    pub end: i64,
    pub label: String,
    /// The row it was drawn on, in the form all three viewers share:
    /// `task:<task>`, `core:<core>`, `sub:<core>:<task>` (a task below an
    /// open core), `tag:<channel>` or `interval:<id>`; a task as in
    /// [`task_name`].
    pub row: String,
}

impl Measurement {
    /// As stored in session files and in the remembered marks.
    pub fn to_mark(&self) -> Value {
        json!({"id": self.id, "ns": self.ns, "end": self.end, "label": self.label, "type": "measurement", "row": self.row})
    }

    /// None when a time is missing.
    pub fn from_mark(m: &Value, default_id: u64) -> Option<Self> {
        let (a, b) = (as_int(m.get("ns"))?, as_int(m.get("end"))?);
        let id = m.get("id").map_or(Some(default_id as i64), |i| as_int(Some(i)))?;
        let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Some(Measurement { id: id.max(0) as u64, ns: a.min(b), end: a.max(b), label: text("label"), row: text("row") })
    }

    /// `moved`: its start and end once `part` of it is dragged `by` that much,
    /// from `lo` to `hi` at most. All of it keeps the time between them; an
    /// end can pass the other one.
    pub fn moved(&self, part: Part, by: i64, (lo, hi): (i64, i64), snap: impl Fn(i64) -> i64) -> (i64, i64) {
        if part == Part::Body {
            let by = (snap(self.ns + by) - self.ns).min(hi - self.end).max(lo - self.ns);
            return (self.ns + by, self.end + by);
        }
        let (at, other) = if part == Part::Start { (self.ns, self.end) } else { (self.end, self.ns) };
        let mut to = snap(at + by).min(hi).max(lo);
        if to == other {
            to += if at > other { 1 } else { -1 };
        }
        (to.min(other), to.max(other))
    }
}

/// What of a measurement is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Start,
    End,
    /// Its line or its badge: all of it.
    Body,
}

/// A kept one where it is drawn, in layout coordinates as in [`Placed`].
#[derive(Clone, Debug)]
pub struct Shown {
    pub id: u64,
    pub lo: f32,
    pub hi: f32,
    pub at: Placed,
}

/// `measurement_at`: the one at `q` and its part that is there, the topmost
/// first.
pub fn part_at(shown: &[Shown], q: Pos2) -> Option<(u64, Part)> {
    shown.iter().rev().find_map(|s| {
        // The middle of a short line still moves all of it.
        let inner = ((s.hi - s.lo) / 3.0).min(8.0);
        let on_line = (q.y - s.at.y).abs() <= 5.0;
        let part = match q.x {
            x if on_line && (-5.0..=inner).contains(&(x - s.lo)) => Part::Start,
            x if on_line && (-inner..=5.0).contains(&(x - s.hi)) => Part::End,
            x if on_line && (s.lo..=s.hi).contains(&x) || s.at.badge.contains(q) => Part::Body,
            _ => return None,
        };
        Some((s.id, part))
    })
}

impl Doc {
    /// `_add_measurement`: keeps the time between two points.
    pub fn add_measurement(&mut self, a: i64, b: i64, row: String) {
        if a == b {
            return;
        }
        self.push_undo();
        let id = self.next_mark_id;
        self.next_mark_id += 1;
        self.measurements.push(Measurement { id, ns: a.min(b), end: a.max(b), label: String::new(), row });
        self.measurements.sort_by_key(|m| m.ns);
    }

    pub fn clear_measurements(&mut self) {
        if !self.measurements.is_empty() {
            self.push_undo();
            self.measurements.clear();
        }
    }

    /// Brings one into view, zooming out if it does not fit.
    pub fn show_measurement(&mut self, m: &Measurement) {
        let (lo, hi) = self.visible_range();
        if (m.end - m.ns) as f64 > (hi - lo) * 0.9 {
            let pad = ((m.end - m.ns) / 10).max(1);
            self.zoom_to_range((m.ns - pad) as f64, (m.end + pad) as f64);
        }
        self.jump_to((m.ns + m.end) as f64 / 2.0);
        self.reveal = Some(Reveal::Key(m.row.clone()));
        self.reveal_how = RevealHow::IfHidden;
    }
}

/// `_measure_task_name`: `Name[id]`. Merge keys hold NUL characters, which do
/// not belong in a CSV file.
fn task_name(merge_key: &str) -> String {
    match merge_key.strip_prefix('\0').and_then(|k| k.split_once('\0')) {
        Some((id, name)) => format!("{name}[{id}]"),
        None => merge_key.to_string(),
    }
}

/// `Measurement::row` of one drawn on this row.
fn row_key(kind: &RowKind) -> String {
    match kind {
        RowKind::Task { mk } => format!("task:{}", task_name(mk)),
        RowKind::CoreSum { core } => format!("core:{core}"),
        RowKind::CoreSub { core, raw, .. } => format!("sub:{core}:{}", task_name(&task_merge_key(raw))),
        RowKind::Sti { ch } => format!("tag:{ch}"),
        RowKind::Interval { id } => format!("interval:{id}"),
    }
}

/// The key of the row nearest to `y` (a position as in [`Row::y`]).
pub fn row_at(rows: &[Row], y: f32) -> String {
    let dist = |r: &Row| (r.y - y).max(y - r.y - r.h);
    rows.iter().min_by(|a, b| dist(a).total_cmp(&dist(b))).map(|r| row_key(&r.kind)).unwrap_or_default()
}

/// `measure_row_moved`: the row of one on row `key` that is dragged from `from`
/// to `to` (as in [`Row::y`]): as many rows on as the pointer went.
pub fn moved_row(rows: &[Row], key: &str, trace: &BtfTrace, from: f32, to: f32) -> String {
    let nearest = |y: f32| {
        let dist = |r: &Row| (r.y - y).max(y - r.y - r.h);
        (0..rows.len()).min_by(|a, b| dist(&rows[*a]).total_cmp(&dist(&rows[*b]))).unwrap_or(0)
    };
    let (start, mut i) = (nearest(from), nearest(to));
    if start == i {
        return key.to_string();
    }
    if let Some(own) = Rows::new(rows).find(key, trace) {
        i = (i + nearest(own.y + own.h / 2.0)).saturating_sub(start);
    }
    row_key(&rows[i.min(rows.len() - 1)].kind)
}

/// The rows by key.
pub struct Rows<'a>(HashMap<String, &'a Row>);

impl<'a> Rows<'a> {
    pub fn new(rows: &'a [Row]) -> Self {
        let mut map = HashMap::new();
        for r in rows {
            map.entry(row_key(&r.kind)).or_insert(r);
        }
        Rows(map)
    }

    /// The row of a measurement, None when it is not shown. A task's row in
    /// one view stands for its row in the other one, and a collapsed core for
    /// its tasks.
    pub fn find(&self, key: &str, trace: &BtfTrace) -> Option<&'a Row> {
        if let Some(r) = self.0.get(key) {
            return Some(r);
        }
        let (core, name) = match key.split_once(':')? {
            ("task", name) => (None, name),
            ("sub", rest) => rest.split_once(':').map(|(c, n)| (Some(c), n))?,
            _ => return None,
        };
        let ran_on = |c: &str| trace.core_task_order.get(c).is_some_and(|raws| raws.iter().any(|raw| task_name(&task_merge_key(raw)) == name));
        let own = core.filter(|c| ran_on(c));
        let others = trace.core_names.iter().map(String::as_str).filter(|c| ran_on(c));
        let tries = own.into_iter().chain(others).flat_map(|c| [format!("sub:{c}:{name}"), format!("core:{c}")]);
        std::iter::once(format!("task:{name}")).chain(tries).find_map(|k| self.0.get(&k).copied())
    }
}

/// The text on the badge.
pub fn badge_text(delta: String, label: &str) -> String {
    let mut s = format!("Δ {delta}");
    if !label.is_empty() {
        s.push_str("  ");
        s.extend(label.chars().take(24));
        if label.chars().count() > 24 {
            s.push('…');
        }
    }
    s
}

/// What to place: the ends along the time, the size of the badge on the
/// screen, and the middle of the row, None when that is not shown.
pub struct Item {
    pub lo: f32,
    pub hi: f32,
    pub badge: Vec2,
    pub row: Option<f32>,
}

/// The visible part of the time axis, and where the rows begin.
pub struct View {
    pub vertical: bool,
    pub lo: f32,
    pub hi: f32,
    pub rows_from: f32,
}

/// Where one is drawn: the height of its line in the rows, and its badge. In
/// layout coordinates (time along x), as the items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub y: f32,
    pub badge: Rect,
}

/// `_draw_measurements`: each on its row, or at the top of the rows when that
/// is not shown. Those that would cover each other move aside. None for what
/// is not in view.
pub fn place(items: &[Item], v: &View) -> Vec<Option<Placed>> {
    let mut out = vec![None; items.len()];
    let mut order: Vec<usize> = (0..items.len()).filter(|i| items[*i].hi >= v.lo && items[*i].lo <= v.hi).collect();
    let row = |i: usize| items[i].row.unwrap_or(f32::NEG_INFINITY);
    order.sort_by(|a, b| row(*a).total_cmp(&row(*b)));
    let mut lines: Vec<(f32, f32, f32)> = vec![];
    let mut badges: Vec<Rect> = vec![];
    for i in order {
        let it = &items[i];
        // The badge's size along the time and across it.
        let (along, across) = if v.vertical { (it.badge.y, it.badge.x) } else { (it.badge.x, it.badge.y) };
        // It sits on the visible part of the line, or beside a short one.
        let (a, b) = (it.lo.max(v.lo), it.hi.min(v.hi));
        let mut at = (a + b - along) / 2.0;
        if b - a < along + 24.0 {
            if it.hi + 6.0 + along <= v.hi {
                at = it.hi + 6.0;
            } else if it.lo - 6.0 - along >= v.lo {
                at = it.lo - 6.0 - along;
            }
        }
        // Side by side in a column only the lines move: a badge is wider than
        // the column, so those that touch, in the next columns too, go below
        // each other.
        let step = if v.vertical { 9.0 } else { across + 2.0 };
        let (start, end) = (it.lo.min(at), it.hi.max(at + along));
        let mut y = it.row.unwrap_or(v.rows_from + across / 2.0 + 4.0);
        while lines.iter().any(|l| (y - l.2).abs() < step && start <= l.1 && l.0 <= end) {
            y += step;
        }
        lines.push((start, end, y));
        let mut top = y - across / 2.0;
        if v.vertical {
            if y > v.rows_from {
                top = top.max(v.rows_from + 2.0); // not below the time column
            }
            while let Some(b) = badges.iter().find(|b| (at - b.left()).abs() < along + 2.0 && top < b.bottom() + 2.0 && b.top() < top + across + 2.0) {
                // A little more than the limit: rounded down to it, the same
                // badge would be found forever.
                at = b.left() + along + 2.5;
            }
        }
        let badge = Rect::from_min_size(egui::pos2(at, top), egui::vec2(along, across));
        badges.push(badge);
        out[i] = Some(Placed { y, badge });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: View = View { vertical: false, lo: 100.0, hi: 1100.0, rows_from: 40.0 };

    fn item(lo: f32, hi: f32, row: Option<f32>) -> Item {
        Item { lo, hi, badge: egui::vec2(80.0, 18.0), row }
    }

    #[test]
    fn the_badge_is_on_the_line_or_beside_a_short_one() {
        let at = |lo, hi| place(&[item(lo, hi, Some(200.0))], &VIEW)[0].map(|p| p.badge.left());
        assert_eq!(at(200.0, 600.0), Some(360.0));
        assert_eq!(at(200.0, 210.0), Some(216.0));
        assert_eq!(at(1050.0, 1090.0), Some(964.0), "no room to the right");
        assert_eq!(at(-9000.0, 9000.0), Some(560.0), "on the visible part");
        assert_eq!((at(0.0, 90.0), at(1101.0, 1200.0)), (None, None));
    }

    #[test]
    fn they_do_not_cover_each_other() {
        let r = Some(200.0);
        let v = place(&[item(200.0, 600.0, r), item(200.0, 500.0, r), item(700.0, 900.0, r), item(300.0, 400.0, Some(224.0)), item(200.0, 500.0, None)], &VIEW);
        let y: Vec<f32> = v.iter().map(|p| p.unwrap().y).collect();
        assert_eq!(y, [200.0, 220.0, 200.0, 244.0, 53.0]);
        for (i, a) in v.iter().enumerate() {
            assert!(v[..i].iter().all(|b| !b.unwrap().badge.intersects(a.unwrap().badge)));
        }
    }

    #[test]
    fn badges_of_neighbouring_columns_stay_apart() {
        let view = View { vertical: true, ..VIEW };
        let v = place(&[item(200.0, 600.0, Some(60.0)), item(200.0, 600.0, Some(86.0)), item(200.0, 600.0, Some(86.0))], &view);
        let v: Vec<Placed> = v.into_iter().flatten().collect();
        assert_eq!(v.iter().map(|p| p.y).collect::<Vec<_>>(), [60.0, 86.0, 95.0]);
        assert_eq!(v[0].badge.top(), 42.0, "not below the time column");
        assert_eq!(v[0].badge.size(), egui::vec2(18.0, 80.0));
        for (i, a) in v.iter().enumerate() {
            assert!(v[..i].iter().all(|b| !b.badge.intersects(a.badge)), "{v:?}");
        }
    }

    /// Positions near a power of two, where the sum is rounded.
    #[test]
    fn badges_that_meet_do_not_hang() {
        let (done, wait) = std::sync::mpsc::channel();
        // In a thread, so that a loop without an end fails and does not hang.
        std::thread::spawn(move || {
            let view = View { vertical: true, lo: 0.0, hi: 2000.0, rows_from: 40.0 };
            let apart = (0..3000).all(|i| {
                // Its badge is 6 px behind it.
                let lo = 1003.7 - 36.0 + i as f32 * 0.00677;
                let it = || Item { lo, hi: lo + 30.0, badge: egui::vec2(60.0, 18.3), row: Some(60.0) };
                let mut along: Vec<f32> = place(&[it(), it(), it()], &view).iter().map(|p| p.unwrap().badge.left()).collect();
                along.sort_by(f32::total_cmp);
                along.windows(2).all(|w| w[1] - w[0] > 20.3 - 0.001)
            });
            done.send(apart).unwrap();
        });
        assert_eq!(wait.recv_timeout(std::time::Duration::from_secs(60)), Ok(true));
    }

    #[test]
    fn its_parts() {
        let shown = |lo, hi| Shown { id: 4, lo, hi, at: place(&[item(lo, hi, Some(200.0))], &VIEW)[0].unwrap() };
        let at = |s: &Shown, x, y| part_at(std::slice::from_ref(s), egui::pos2(x, y)).map(|p| p.1);
        let s = shown(200.0, 600.0);
        assert_eq!([196.0, 207.0, 230.0, 400.0, 595.0, 604.0, 606.0].map(|x| at(&s, x, 202.0)), [Some(Part::Start), Some(Part::Start), Some(Part::Body), Some(Part::Body), Some(Part::End), Some(Part::End), None]);
        assert_eq!((at(&s, 400.0, 208.0), at(&s, 230.0, 208.0)), (Some(Part::Body), None), "the badge is higher than the line");
        // The middle of a short line still moves all of it.
        let s = shown(200.0, 212.0);
        assert_eq!([200.0, 206.0, 212.0, 225.0].map(|x| at(&s, x, 200.0)), [Some(Part::Start), Some(Part::Body), Some(Part::End), Some(Part::Body)]);
    }

    #[test]
    fn moved_within_the_trace() {
        let m = Measurement { id: 1, ns: 100, end: 400, label: String::new(), row: String::new() };
        let to = |part, by| m.moved(part, by, (0, 1000), |t| t);
        assert_eq!([to(Part::Body, 50), to(Part::Body, -500), to(Part::Body, 5000)], [(150, 450), (0, 300), (700, 1000)]);
        assert_eq!([to(Part::End, 50), to(Part::Start, 500), to(Part::End, -300), to(Part::End, 9000)], [(100, 450), (400, 600), (100, 101), (100, 1000)]);
        assert_eq!((m.moved(Part::Body, 5, (0, 1000), |_| 200), m.moved(Part::Start, 5, (0, 1000), |_| 200)), ((200, 500), (200, 400)));
    }

    #[test]
    fn tasks_are_named_as_text() {
        assert_eq!(task_name(&task_merge_key("[0/3]CS")), "CS[3]");
        assert_eq!(task_name(&task_merge_key("TICK")), "TICK");
    }

    #[test]
    fn long_labels_are_cut() {
        assert_eq!(badge_text("5 us".into(), ""), "Δ 5 us");
        assert_eq!(badge_text("5 us".into(), "é"), "Δ 5 us  é");
        assert_eq!(badge_text("5 us".into(), &"é".repeat(25)), format!("Δ 5 us  {}…", "é".repeat(24)));
    }

    #[test]
    fn a_mark_without_an_end_is_none() {
        let m = Measurement { id: 3, ns: 5, end: 9, label: "a".into(), row: "task:x".into() };
        assert_eq!(Measurement::from_mark(&m.to_mark(), 1), Some(m));
        assert_eq!(Measurement::from_mark(&json!({"ns": 9, "end": 5}), 7).map(|m| (m.id, m.ns, m.end)), Some((7, 5, 9)));
        assert_eq!(Measurement::from_mark(&json!({"ns": 9, "end": null}), 7), None);
    }
}
