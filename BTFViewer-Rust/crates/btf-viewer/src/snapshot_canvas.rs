//! The picture in the Snapshot Editor and what is drawn on it, for the
//! graphics card: it scales the picture, and gets of the annotations only the
//! tiles that have changed.

use btf_core::snapshot::layer::{At, Layer, SIDE};
use btf_core::snapshot::render::{outside_crop, premul, shrink, Glyphs, Part, CROP_DIM};
use btf_core::snapshot::Editor;
use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::HashMap;

/// Zooming is over after this time, in seconds: until then the graphics card
/// alone makes the picture smaller, which is not as sharp.
const REST: f64 = 0.15;

pub struct Canvas {
    /// The picture as it is, in parts no larger than a texture can be: the
    /// first pixel, and the size.
    whole: Vec<([usize; 2], [usize; 2], TextureHandle)>,
    /// Made smaller, to a size in pixels of the screen.
    small: Option<([f64; 2], [usize; 2], TextureHandle)>,
    /// The size it has now, and since when.
    size: [f64; 2],
    since: f64,
    /// It is zoomed again and again.
    zooming: bool,
    layers: [(Layer, HashMap<At, TextureHandle>); 2],
}

impl Default for Canvas {
    fn default() -> Canvas {
        let layer = |part| (Layer::new(part), HashMap::new());
        Canvas { whole: vec![], small: None, size: [0.0; 2], since: 0.0, zooming: false, layers: [layer(Part::Shapes), layer(Part::Marks)] }
    }
}

fn picture(size: [usize; 2], px: impl Iterator<Item = [u8; 4]>) -> ColorImage {
    ColorImage::new(size, px.map(|c| Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3])).collect())
}

/// `r` with the part `uv` of a texture, exactly there: not smoothed.
fn image(ui: &Ui, clip: Rect, t: &TextureHandle, r: Rect, uv: Rect) {
    ui.painter().with_clip_rect(clip).image(t.id(), r, uv, Color32::WHITE);
}

const ALL: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1.0, 1.0) };

impl Canvas {
    /// Draws what is seen in `vis` of the editor's canvas at `canvas`.
    pub fn show(&mut self, ui: &Ui, ed: &mut Editor, g: Option<&Glyphs>, canvas: Rect, vis: Rect) {
        let ppp = ui.ctx().pixels_per_point();
        let clip = vis.intersect(ui.clip_rect());
        self.show_picture(ui, ed, canvas, clip);

        let x = |v: f32| ((v - canvas.left()) * ppp) as f64;
        let y = |v: f32| ((v - canvas.top()) * ppp) as f64;
        let view = (x(vis.left()).floor() as i64, y(vis.top()).floor() as i64, x(vis.right()).ceil() as i64, y(vis.bottom()).ceil() as i64);
        let changed = std::mem::take(&mut ed.dirty);
        for (n, (layer, shown)) in self.layers.iter_mut().enumerate() {
            for at in layer.update(ed, g, ppp as f64, view, changed) {
                let Some(px) = layer.tile(at) else {
                    shown.remove(&at);
                    continue;
                };
                let img = picture([SIDE as usize; 2], px.iter().copied());
                match shown.get_mut(&at) {
                    Some(t) => t.set(img, TextureOptions::NEAREST),
                    None => {
                        shown.insert(at, ui.ctx().load_texture("snap_tile", img, TextureOptions::NEAREST));
                    }
                }
            }
            let corner = |x: i64, y: i64| canvas.min + Vec2::new((x * SIDE) as f32, (y * SIDE) as f32) / ppp;
            for (&(x, y), t) in shown.iter() {
                image(ui, clip, t, Rect::from_min_max(corner(x, y), corner(x + 1, y + 1)), ALL);
            }
            if n == 0 {
                // To whole pixels, so that the parts meet.
                let at = |x: f64, y: f64| canvas.min + Vec2::new((x * ed.scale * ppp as f64).round() as f32, (y * ed.scale * ppp as f64).round() as f32) / ppp;
                let mut dark = egui::Mesh::default();
                for (x, y, w, h) in outside_crop(ed) {
                    dark.add_colored_rect(Rect::from_min_max(at(x, y), at(x + w, y + h)), Color32::from_rgba_unmultiplied(CROP_DIM[0], CROP_DIM[1], CROP_DIM[2], CROP_DIM[3]));
                }
                ui.painter().with_clip_rect(clip).add(dark);
            }
        }
    }

    fn show_picture(&mut self, ui: &Ui, ed: &Editor, canvas: Rect, clip: Rect) {
        let ctx = ui.ctx();
        let (ppp, now, side) = (ctx.pixels_per_point(), ctx.input(|i| i.time), ctx.input(|i| i.max_texture_side));
        let size = [ed.disp_w as f64 * ppp as f64, ed.disp_h as f64 * ppp as f64];
        let first = self.size == [0.0; 2];
        if self.size != size {
            self.zooming = !first && now - self.since < REST;
            (self.size, self.since) = (size, now);
        }
        let less = size[0] < ed.img.w as f64 && size.iter().all(|s| *s <= side as f64);
        let left = REST - (now - self.since);
        if less && self.small.as_ref().is_none_or(|s| s.0 != size) {
            if self.zooming && left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left + 0.001));
            } else {
                let (px, w, h) = shrink(&ed.img, (size[0], size[1]));
                let img = picture([w, h], px.into_iter());
                self.small = Some((size, [w, h], ctx.load_texture("snap_small", img, TextureOptions::NEAREST)));
            }
        }
        if let Some((_, [w, h], t)) = self.small.as_ref().filter(|s| less && s.0 == size) {
            image(ui, clip, t, Rect::from_min_size(canvas.min, Vec2::new(*w as f32, *h as f32) / ppp), ALL);
            // It takes a moment, best before it is needed.
            if self.whole.is_empty() {
                if left > 0.0 || first {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0) + 0.001));
                } else {
                    self.load(ctx, ed, side);
                }
            }
            return;
        }
        self.load(ctx, ed, side);
        // Only what is seen: far outside the graphics card is not exact.
        let step = canvas.size() / Vec2::new(ed.img.w as f32, ed.img.h as f32);
        let (from, to) = (((clip.min - canvas.min) / step).floor(), ((clip.max - canvas.min) / step).ceil());
        let seen = Rect::from_min_max(from.to_pos2(), to.to_pos2());
        for ([x, y], [w, h], t) in &self.whole {
            let all = Rect::from_min_size(Pos2::new(*x as f32, *y as f32), Vec2::new(*w as f32, *h as f32));
            let part = all.intersect(seen);
            if part.is_positive() {
                let on = |p: Pos2| canvas.min + p.to_vec2() * step;
                let uv = |p: Pos2| ((p - all.min) / all.size()).to_pos2();
                image(ui, clip, t, Rect::from_min_max(on(part.min), on(part.max)), Rect::from_min_max(uv(part.min), uv(part.max)));
            }
        }
    }

    /// The whole picture goes to the graphics card, once.
    fn load(&mut self, ctx: &egui::Context, ed: &Editor, side: usize) {
        if !self.whole.is_empty() {
            return;
        }
        let options = TextureOptions { magnification: egui::TextureFilter::Nearest, ..TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)) };
        let (all_w, all_h) = (ed.img.w as usize, ed.img.h as usize);
        for y in (0..all_h).step_by(side) {
            for x in (0..all_w).step_by(side) {
                let (w, h) = (side.min(all_w - x), side.min(all_h - y));
                let rows = (y..y + h).flat_map(|y| ed.img.px[(y * all_w + x) * 4..][..w * 4].as_chunks::<4>().0);
                let img = picture([w, h], rows.map(|c| premul(*c)));
                self.whole.push(([x, y], [w, h], ctx.load_texture("snap_whole", img, options)));
            }
        }
    }
}
