//! What is painted over the picture, kept in tiles: a change paints and hands
//! out only those that look different, and moving the view only new ones.

use super::editor::Editor;
use super::render::{paint_part, Glyphs, Part};
use std::collections::{HashMap, HashSet};
use tiny_skia as ts;

/// The side of a tile in device pixels.
pub const SIDE: i64 = 256;

/// What is painted around the tiles: the smoothing of a line is not the same
/// next to where it is cut off.
const PAD: i64 = 4;

/// The place of a tile on the canvas, in tiles.
pub type At = (i64, i64);

pub struct Layer {
    part: Part,
    /// What the tiles were painted for: the scales, and the size of the canvas.
    key: Option<[u64; 4]>,
    /// The ones with something on them: premultiplied, row by row.
    tiles: HashMap<At, Vec<[u8; 4]>>,
    /// The ones that are as the editor is now, also the empty ones.
    known: HashSet<At>,
    /// To paint on; empty in between.
    paper: Option<ts::Pixmap>,
}

impl Layer {
    pub fn new(part: Part) -> Layer {
        Layer { part, key: None, tiles: HashMap::new(), known: HashSet::new(), paper: None }
    }

    /// The pixels of a tile, if there are any.
    pub fn tile(&self, at: At) -> Option<&[[u8; 4]]> {
        self.tiles.get(&at).map(Vec::as_slice)
    }

    /// Paints what is missing of the device pixels (x0, y0) to (x1, y1) of the
    /// canvas; all of it if the editor has `changed`. Returns the tiles that
    /// are not what they were.
    pub fn update(&mut self, ed: &Editor, g: Option<&Glyphs>, dpr: f64, (x0, y0, x1, y1): (i64, i64, i64, i64), changed: bool) -> Vec<At> {
        let mut out = vec![];
        let key = [dpr, ed.scale, ed.disp_w as f64, ed.disp_h as f64].map(f64::to_bits);
        if self.key != Some(key) {
            self.key = Some(key);
            out.extend(self.tiles.drain().map(|t| t.0));
            self.known.clear();
        } else if changed {
            self.known.clear();
        }
        if x0 >= x1 || y0 >= y1 {
            return out;
        }
        let (cols, rows) = (x0.div_euclid(SIDE)..(x1 - 1).div_euclid(SIDE) + 1, y0.div_euclid(SIDE)..(y1 - 1).div_euclid(SIDE) + 1);
        // Not more than the view needs, and what is next to it.
        let near = |at: &At| (cols.start - 1..=cols.end).contains(&at.0) && (rows.start - 1..=rows.end).contains(&at.1);
        self.known.retain(near);
        self.tiles.retain(|at, _| {
            let keep = near(at);
            if !keep {
                out.push(*at);
            }
            keep
        });
        let new: Vec<At> = rows.flat_map(|y| cols.clone().map(move |x| (x, y))).filter(|at| !self.known.contains(at)).collect();
        let ends = |v: &mut dyn Iterator<Item = i64>| v.fold((i64::MAX, i64::MIN), |e, v| (e.0.min(v), e.1.max(v)));
        if new.is_empty() {
            return out;
        }
        let ((cx0, cx1), (cy0, cy1)) = (ends(&mut new.iter().map(|t| t.0)), ends(&mut new.iter().map(|t| t.1)));
        let (w, h) = (((cx1 - cx0 + 1) * SIDE + 2 * PAD) as u32, ((cy1 - cy0 + 1) * SIDE + 2 * PAD) as u32);
        if self.paper.as_ref().is_none_or(|p| p.width() < w || p.height() < h) {
            let (pw, ph) = self.paper.as_ref().map_or((0, 0), |p| (p.width(), p.height()));
            self.paper = ts::Pixmap::new(w.max(pw), h.max(ph));
        }
        let Some(paper) = &mut self.paper else {
            return out;
        };
        let touched = paint_part(ed, g, dpr, paper, (cx0 * SIDE - PAD, cy0 * SIDE - PAD), self.part);
        let wide = paper.width() as usize;
        let side = SIDE as usize;
        for at in new {
            self.known.insert(at);
            let (left, top) = ((at.0 - cx0) * SIDE + PAD, (at.1 - cy0) * SIDE + PAD);
            let on = touched.iter().any(|t| t.0 < left + SIDE && left < t.2 && t.1 < top + SIDE && top < t.3);
            let px = paper.data();
            let row = |y: usize| rows_of(&px[((top as usize + y) * wide + left as usize) * 4..][..side * 4]);
            if !on || (0..side).all(|y| row(y).iter().all(|p| *p == [0; 4])) {
                if self.tiles.remove(&at).is_some() {
                    out.push(at);
                }
                continue;
            }
            let old = self.tiles.entry(at).or_default();
            if old.is_empty() || (0..side).any(|y| old[y * side..][..side] != *row(y)) {
                old.clear();
                (0..side).for_each(|y| old.extend_from_slice(row(y)));
                out.push(at);
            }
        }
        for (l, t, r, b) in touched {
            for y in t..b {
                paper.data_mut()[(y as usize * wide + l as usize) * 4..][..(r - l) as usize * 4].fill(0);
            }
        }
        out
    }
}

fn rows_of(px: &[u8]) -> &[[u8; 4]] {
    px.as_chunks().0
}

#[cfg(test)]
mod tests {
    use super::super::editor::Image;
    use super::super::ops::{run_op, Run};
    use super::super::render::{outside_crop, render_canvas, CROP_DIM};
    use super::*;
    use serde_json::{json, Value};
    use std::sync::Arc;

    /// The view put together from the layers: the picture, the shapes, the
    /// dark around the crop, the marks.
    fn composed(ed: &Editor, bare: &Editor, layers: &[Layer; 2], dpr: f64, view: (i64, i64, i64, i64)) -> Vec<[u8; 4]> {
        let (w, h) = ((view.2 - view.0) as usize, (view.3 - view.1) as usize);
        let pm = render_canvas(bare, None, dpr, (view.0, view.1, w as u32, h as u32)).unwrap();
        let mut all: Vec<[u8; 4]> = rows_of(pm.data()).to_vec();
        let over = |to: &mut [u8; 4], s: [u8; 4]| (0..4).for_each(|c| to[c] = (s[c] as u32 + (to[c] as u32 * (255 - s[3] as u32) + 127) / 255).min(255) as u8);
        let k = dpr * ed.scale;
        let dark = outside_crop(ed);
        for (i, to) in all.iter_mut().enumerate() {
            let (x, y) = (view.0 + (i % w) as i64, view.1 + (i / w) as i64);
            for (n, l) in layers.iter().enumerate() {
                if let Some(t) = l.tile((x.div_euclid(SIDE), y.div_euclid(SIDE))) {
                    over(to, t[(y.rem_euclid(SIDE) * SIDE + x.rem_euclid(SIDE)) as usize]);
                }
                let (cx, cy) = ((x as f64 + 0.5) / k, (y as f64 + 0.5) / k);
                if n == 0 && dark.iter().any(|r| r.0 <= cx && cx < r.0 + r.2 && r.1 <= cy && cy < r.1 + r.3) {
                    over(to, CROP_DIM);
                }
            }
        }
        all
    }

    /// After any edit, scroll or zoom the tiles show what painting all of it
    /// anew does, and the paper is empty again.
    #[test]
    fn tiles_are_what_painting_it_all_gives() {
        let (w, h) = (700u32, 500u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % w / 3) as u8, (i / w / 2) as u8, 90, 255]).collect();
        let img = Arc::new(Image { w, h, px });
        let of_seed = &|seed: u64| {
            let g = Glyphs::system_bold();
            let (mut updates, mut few) = (0, 0);
            let mut n = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut dice = |to: u64| {
                n ^= n << 13;
                n ^= n >> 7;
                n ^= n << 17;
                (n >> 20) % to
            };
            let dpr = [1.0, 2.0, 1.25][seed as usize % 3];
            let mut ed = Editor::new(img.clone(), (1600.0, 1000.0));
            let mut run = Run::default();
            let mut layers = [Layer::new(Part::Shapes), Layer::new(Part::Marks)];
            let mut from = (0.0, 0.0);
            for step in 0..90 {
                let mut ops: Vec<Value> = vec![];
                let scaled = |v: f64, ed: &Editor| (v * ed.scale).round();
                let (x, y) = (dice(w as u64) as f64, dice(h as u64) as f64);
                let (px, py) = (scaled(x, &ed), scaled(y, &ed));
                match dice(12) {
                    0..=3 => {
                        let t = ["arrow", "dblarrow", "line", "rect", "circle", "highlight", "blur", "crop", "badge"][dice(9) as usize];
                        ops.extend([json!({"op": "tool", "t": t}), json!({"op": "press", "x": px, "y": py}), json!({"op": "move", "x": px + 40.0, "y": py - 30.0})]);
                        if dice(3) > 0 {
                            ops.push(json!({"op": "release", "x": px + 40.0, "y": py - 30.0}));
                        }
                    }
                    4 => ops.extend([json!({"op": "tool", "t": "text"}), json!({"op": "press", "x": px, "y": py}), json!({"op": "release", "x": px, "y": py}), json!({"op": "text", "s": "Here: Ág"}), json!({"op": "commit"})]),
                    5 | 6 => ops.extend([json!({"op": "tool", "t": "select"}), json!({"op": "press", "x": px, "y": py}), json!({"op": "move", "x": px + 25.0, "y": py + 13.0}), json!({"op": "release", "x": px + 25.0, "y": py + 13.0})]),
                    7 => ops.push(json!({"op": "insp_text", "s": "Label"})),
                    8 => from = (x, y),
                    9 if step % 2 == 0 => {
                        ed.set_fit_scale([0.31, 0.5, 0.8, 1.0, 1.7][dice(5) as usize]);
                        from = (0.0, 0.0);
                    }
                    9 => ed.undo(),
                    10 => ed.set_dashed(dice(2) == 0),
                    _ => ed.set_default_width(1 + dice(12) as i64),
                }
                for op in &ops {
                    run_op(&mut ed, &mut run, op);
                }
                let size = ((ed.disp_w as f64 * dpr) as i64, (ed.disp_h as f64 * dpr) as i64);
                let at = |v: f64, all: i64| ((v * dpr) as i64).clamp(0, (all - 60).max(0));
                let (x0, y0) = (at(from.0, size.0), at(from.1, size.1));
                let view = (x0, y0, size.0.min(x0 + 520), size.1.min(y0 + 390));
                let changed = std::mem::take(&mut ed.dirty);
                for l in &mut layers {
                    let new = l.update(&ed, g.as_ref(), dpr, view, changed);
                    updates += 1;
                    few += (new.len() <= 2) as usize;
                    assert!(l.paper.as_ref().is_none_or(|p| p.data().iter().all(|b| *b == 0)), "something is left on the paper");
                    if changed {
                        assert_eq!(l.update(&ed, g.as_ref(), dpr, view, true), [], "nothing has changed since");
                    }
                }
                let mut bare = Editor::new(img.clone(), (1600.0, 1000.0));
                bare.set_fit_scale(ed.scale);
                (bare.scale, bare.disp_w, bare.disp_h) = (ed.scale, ed.disp_w, ed.disp_h);
                let got = composed(&ed, &bare, &layers, dpr, view);
                // With some more around it: what is cut off ends differently.
                let wide = (view.2 - view.0) as usize;
                let more = render_canvas(&ed, g.as_ref(), dpr, (view.0 - 8, view.1 - 8, wide as u32 + 16, (view.3 - view.1) as u32 + 16)).unwrap();
                let want: Vec<[u8; 4]> = (0..got.len()).map(|i| rows_of(more.data())[(i / wide + 8) * (wide + 16) + i % wide + 8]).collect();
                let k = dpr * ed.scale;
                // The edge of the dark is smoothed there, and not here.
                let at_edge = |i: usize| {
                    let (x, y) = ((view.0 + (i % wide) as i64) as f64 + 0.5, (view.1 + (i / wide) as i64) as f64 + 0.5);
                    ed.crop.as_ref().is_some_and(|c| [c.x, c.x + c.w].iter().any(|e| (e * k - x).abs() < 1.5) || [c.y, c.y + c.h].iter().any(|e| (e * k - y).abs() < 1.5))
                };
                // From another corner lines are smoothed a little differently, by
                // up to 3 of the 16 steps there are.
                let off = |by: u8| got.iter().zip(&want).enumerate().filter(|(i, (a, b))| (0..4).any(|c| a[c].abs_diff(b[c]) > by) && !at_edge(*i)).count();
                assert!(off(60) == 0 && off(4) * 500 <= got.len(), "{} and {} pixels, seed {seed}, step {step}, scale {}, view {view:?}: {ops:?}", off(60), off(4), ed.scale);
            }
            (updates, few)
        };
        let all: Vec<(usize, usize)> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..6).map(|seed| s.spawn(move || of_seed(seed))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let (updates, few) = all.iter().fold((0, 0), |n, r| (n.0 + r.0, n.1 + r.1));
        assert!(few * 2 > updates, "most changes are small: {few} of {updates}");
    }
}
