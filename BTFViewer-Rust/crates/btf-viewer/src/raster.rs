//! Paints a frame of the app in memory: `snapshot` draws its pictures, and
//! tests look at a window, without one on the screen.

use egui::epaint::{ClippedPrimitive, ImageData, Mesh, Primitive};
use egui::{Color32, ColorImage, Pos2, Rect, TextureFilter, TextureId, TextureOptions, TexturesDelta};
use std::collections::HashMap;

#[derive(Default)]
pub struct Textures(HashMap<TextureId, (ColorImage, TextureOptions)>);

impl Textures {
    pub fn update(&mut self, d: &TexturesDelta) {
        for (id, delta) in d.set.iter().flat_map(|(id, all)| all.iter().map(move |x| (id, x))) {
            let ImageData::Color(img) = &delta.image;
            match (delta.pos, self.0.get_mut(id)) {
                (Some([x, y]), Some((t, _))) => {
                    let ([w, h], tw) = (img.resolution(), t.width());
                    for row in 0..h {
                        t.pixels_mut()[(y + row) * tw + x..][..w].copy_from_slice(&img.pixels()[row * w..][..w]);
                    }
                }
                _ => {
                    self.0.insert(*id, ((**img).clone(), delta.options));
                }
            }
        }
        for id in &d.free {
            self.0.remove(id);
        }
    }

    /// The part `r` (in points) of a frame, `ppp` pixels per point.
    pub fn paint(&self, shapes: &[ClippedPrimitive], r: Rect, ppp: f32) -> ColorImage {
        let size = [(r.width() * ppp).round() as usize, (r.height() * ppp).round() as usize];
        let mut out = ColorImage::filled(size, Color32::BLACK);
        for p in shapes {
            let Primitive::Mesh(m) = &p.primitive else { continue };
            let Some(t) = self.0.get(&m.texture_id) else { continue };
            let clip = p.clip_rect.intersect(r).translate(-r.min.to_vec2());
            mesh(&mut out, m, &t.0, t.1.magnification == TextureFilter::Nearest, r.min, Rect::from_min_max(clip.min * ppp, clip.max * ppp), ppp);
        }
        out
    }
}

/// `hard`: larger than it is, the texture shows its pixels.
fn mesh(out: &mut ColorImage, m: &Mesh, tex: &ColorImage, hard: bool, origin: Pos2, clip: Rect, ppp: f32) {
    let size = out.resolution();
    let edge = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    for t in m.indices.chunks_exact(3) {
        let mut v = [0, 1, 2].map(|i| m.vertices[t[i] as usize]);
        for q in &mut v {
            q.pos = ((q.pos - origin) * ppp).to_pos2();
        }
        let mut area = edge(v[0].pos, v[1].pos, v[2].pos);
        if area == 0.0 {
            continue;
        }
        if area < 0.0 {
            v.swap(1, 2);
            area = -area;
        }
        let all = Rect::from_points(&v.map(|q| q.pos));
        let hard = hard && Rect::from_points(&v.map(|q| q.uv)).width() * tex.width() as f32 <= all.width();
        let b = all.intersect(clip);
        // The edges a pixel centre may lie on: the top and the left ones.
        let owns = |a: Pos2, b: Pos2| (a.y == b.y && b.x > a.x) || b.y < a.y;
        let own = [owns(v[1].pos, v[2].pos), owns(v[2].pos, v[0].pos), owns(v[0].pos, v[1].pos)];
        let first = |x: f32| (x - 0.5).ceil().max(0.0) as usize;
        for y in first(b.top())..first(b.bottom()).min(size[1]) {
            for x in first(b.left())..first(b.right()).min(size[0]) {
                let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w = [edge(v[1].pos, v[2].pos, p), edge(v[2].pos, v[0].pos, p), edge(v[0].pos, v[1].pos, p)];
                if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !own[i])) {
                    continue;
                }
                let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| f(i) * w[i] / area).sum::<f32>();
                let (tu, tv) = (mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                let s = if hard { nearest(tex, tu, tv) } else { sample(tex, tu, tv) };
                let at = &mut out.pixels_mut()[y * size[0] + x];
                let c: [f32; 4] = std::array::from_fn(|k| mix(&|i| v[i].color.to_array()[k] as f32) * s[k] / 255.0);
                let under = at.to_array();
                let n: [u8; 4] = std::array::from_fn(|k| (c[k] + under[k] as f32 * (1.0 - c[3] / 255.0)).round().clamp(0.0, 255.0) as u8);
                *at = Color32::from_rgba_premultiplied(n[0], n[1], n[2], n[3]);
            }
        }
    }
}

fn nearest(t: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let at = |v: f32, n: usize| ((v * n as f32).max(0.0) as usize).min(n - 1);
    t.pixels()[at(v, t.height()) * t.width() + at(u, t.width())].to_array().map(f32::from)
}

/// A texture between its four nearest pixels.
fn sample(t: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = t.resolution();
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let get = |dx: f32, dy: f32| {
        let cx = (x.floor() + dx).clamp(0.0, w as f32 - 1.0) as usize;
        let cy = (y.floor() + dy).clamp(0.0, h as f32 - 1.0) as usize;
        t.pixels()[cy * w + cx].to_array()
    };
    let c = [get(0.0, 0.0), get(1.0, 0.0), get(0.0, 1.0), get(1.0, 1.0)];
    std::array::from_fn(|k| {
        let top = c[0][k] as f32 * (1.0 - fx) + c[1][k] as f32 * fx;
        let low = c[2][k] as f32 * (1.0 - fx) + c[3][k] as f32 * fx;
        top * (1.0 - fy) + low * fy
    })
}

/// The pictures one below the other.
pub fn stack(parts: &[ColorImage]) -> ColorImage {
    let w = parts.iter().map(ColorImage::width).max().unwrap_or(0);
    let h = parts.iter().map(ColorImage::height).sum();
    let mut out = ColorImage::filled([w, h], Color32::BLACK);
    let mut y = 0;
    for p in parts {
        for (row, line) in p.pixels().chunks_exact(p.width().max(1)).enumerate() {
            out.pixels_mut()[(y + row) * w..][..line.len()].copy_from_slice(line);
        }
        y += p.height();
    }
    out
}

pub fn save(img: &ColorImage, path: &std::path::Path) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut e = png::Encoder::new(file, img.width() as u32, img.height() as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    // 72 dpi, as Qt saves it.
    e.set_pixel_dims(Some(png::PixelDimensions { xppu: 2835, yppu: 2835, unit: png::Unit::Meter }));
    e.write_header().and_then(|mut w| w.write_image_data(img.as_raw())).map_err(std::io::Error::other)
}
