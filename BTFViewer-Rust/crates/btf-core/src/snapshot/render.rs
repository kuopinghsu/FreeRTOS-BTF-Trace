//! Paints the Snapshot Editor like `QPainter` does: `_AnnotationCanvas.paintEvent`
//! (on-screen canvas) and `_render_final_pixmap` (the exported image), with
//! tiny-skia for vector work, Qt's own fixed-point nearest-neighbour image
//! scaling (background, blur pixelation) and HarfBuzz-shaped glyph outlines
//! of the bold UI face (`QFont()` + `setBold(True)`).

use super::editor::{Editor, Image};
use super::model::*;
use super::pymath::{q_round, round_int};
use tiny_skia as ts;

// ============================================================ glyphs

/// A font face for annotation text (`QFont()` bold: Apple SD Gothic Neo
/// Bold on macOS), shaped with rustybuzz and measured in Qt's 26.6 units.
pub struct Glyphs {
    data: Vec<u8>,
    index: u32,
}

/// Bold UI faces in `_CJK_FAMILY_PREFERENCE` order (same files `fonts.rs` loads).
const BOLD_FACES: &[(&str, u32)] = &[
    ("C:\\Windows\\Fonts\\malgunbd.ttf", 0),
    ("/mnt/c/Windows/Fonts/malgunbd.ttf", 0),
    ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 6),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 1),
    ("/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc", 1),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 1),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Bold.ttc", 1),
    ("/System/Library/Fonts/Helvetica.ttc", 1),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0),
];

impl Glyphs {
    pub fn from_bytes(data: Vec<u8>, index: u32) -> Option<Glyphs> {
        rustybuzz::Face::from_slice(&data, index)?;
        Some(Glyphs { data, index })
    }

    /// The first installed bold UI face.
    pub fn system_bold() -> Option<Glyphs> {
        BOLD_FACES.iter().find_map(|(p, i)| Glyphs::from_bytes(std::fs::read(p).ok()?, *i))
    }

    fn face(&self) -> rustybuzz::Face<'_> {
        rustybuzz::Face::from_slice(&self.data, self.index).expect("checked in from_bytes")
    }

    /// `QFontMetricsF.ascent()` / `.descent()` (QFixed, truncated to 1/64).
    pub fn ascent_descent_f(&self, px: f64) -> (f64, f64) {
        let f = self.face();
        let upem = f.units_per_em() as f64;
        let q = |v: f64| (v * px / upem * 64.0).trunc() / 64.0;
        (q(f.ascender() as f64), q(-(f.descender() as f64)))
    }

    /// `QFontMetrics.ascent()` (int).
    pub fn ascent(&self, px: f64) -> i64 {
        q_round(self.ascent_descent_f(px).0)
    }

    /// Shaped glyphs: (glyph id, pen x in 26.6, x offset 26.6, y offset 26.6)
    /// and the total advance (26.6).
    fn shape(&self, text: &str, px: f64) -> (Vec<(u16, i64, i64, i64)>, i64) {
        let f = self.face();
        let upem = f.units_per_em() as f64;
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        buf.guess_segment_properties();
        let out = rustybuzz::shape(&f, &[], buf);
        let k = px * 64.0 / upem;
        let mut pen = 0i64;
        let mut v = Vec::new();
        for (info, pos) in out.glyph_infos().iter().zip(out.glyph_positions()) {
            let gid = info.glyph_id as u16;
            let base = f.glyph_hor_advance(rustybuzz::ttf_parser::GlyphId(gid)).unwrap_or(0) as f64;
            v.push((gid, pen, q_round(pos.x_offset as f64 * k), q_round(pos.y_offset as f64 * k)));
            pen += (base * k).trunc() as i64 + q_round((pos.x_advance as f64 - base) * k);
        }
        (v, pen)
    }

    /// `QFontMetricsF.horizontalAdvance`
    pub fn advance_f(&self, text: &str, px: f64) -> f64 {
        self.shape(text, px).1 as f64 / 64.0
    }

    /// `QFontMetrics.horizontalAdvance` (int).
    pub fn advance(&self, text: &str, px: f64) -> i64 {
        q_round(self.advance_f(text, px))
    }

    /// `QPainterPath.addText(QPointF(x, baseline), font, text)`.
    pub fn text_path(&self, text: &str, px: f64, x: f64, baseline: f64) -> Option<ts::Path> {
        let f = self.face();
        let s = (px / f.units_per_em() as f64) as f32;
        let (glyphs, _) = self.shape(text, px);
        let mut pb = ts::PathBuilder::new();
        for (gid, pen, xo, yo) in glyphs {
            let mut o = Outline {
                pb: &mut pb,
                ox: (x + (pen + xo) as f64 / 64.0) as f32,
                oy: (baseline - yo as f64 / 64.0) as f32,
                s,
            };
            f.outline_glyph(rustybuzz::ttf_parser::GlyphId(gid), &mut o);
        }
        pb.finish()
    }
}

struct Outline<'a> {
    pb: &'a mut ts::PathBuilder,
    ox: f32,
    oy: f32,
    s: f32,
}

impl rustybuzz::ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.ox + x * self.s, self.oy - y * self.s);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.ox + x * self.s, self.oy - y * self.s);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.pb.quad_to(self.ox + x1 * self.s, self.oy - y1 * self.s, self.ox + x * self.s, self.oy - y * self.s);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.ox + x1 * self.s,
            self.oy - y1 * self.s,
            self.ox + x2 * self.s,
            self.oy - y2 * self.s,
            self.ox + x * self.s,
            self.oy - y * self.s,
        );
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

// ============================================================ Qt image scaling

/// Premultiplied RGBA pixels with a row length.
pub struct Px<'a> {
    pub data: &'a [[u8; 4]],
    pub w: usize,
    pub h: usize,
}

fn src_over(dst: &mut [u8; 4], s: [u8; 4]) {
    if s[3] == 255 {
        *dst = s;
        return;
    }
    let ia = 255 - s[3] as u32;
    for c in 0..4 {
        dst[c] = (s[c] as u32 + (dst[c] as u32 * ia + 127) / 255).min(255) as u8;
    }
}

/// `qt_scale_image_32bit` (qblendfunctions.cpp): the raster engine's
/// nearest-neighbour scaled blit, in 16.16 fixed point. `target` and
/// `src_rect` are (x, y, w, h); `clip` is the integer device clip.
pub fn qt_scale_image_32(dst: &mut [[u8; 4]], dst_w: usize, src: &Px, target: (f64, f64, f64, f64), src_rect: (f64, f64, f64, f64), clip: (i64, i64, i64, i64)) {
    let sx = src_rect.2 / target.2;
    let sy = src_rect.3 / target.3;
    let ix = (65536.0 * sx) as i32;
    let iy = (65536.0 * sy) as i32;
    // targetRect.normalized().toRect().intersected(clip)
    let (l, t) = (q_round(target.0), q_round(target.1));
    let (r, b) = (q_round(target.0 + target.2), q_round(target.1 + target.3));
    let (cl, ct, cr, cb) = (clip.0, clip.1, clip.0 + clip.2, clip.1 + clip.3);
    let (tl, tt, tr, tb) = (l.max(cl), t.max(ct), r.min(cr), b.min(cb));
    if tr <= tl || tb <= tt {
        return;
    }
    let (tx1, ty1, w, mut h) = (tl, tt, tr - tl, tb - tt);
    let dstx = ((tx1 as f64 + 0.5 - target.0) * sx * 65536.0).ceil() as i64 - 1;
    let basex = ((src_rect.0 * 65536.0) as u32).wrapping_add(dstx as u32);
    let dsty = ((ty1 as f64 + 0.5 - target.1) * sy * 65536.0).ceil() as i64 - 1;
    let mut srcy = ((src_rect.1 * 65536.0) as u32).wrapping_add(dsty as u32);
    let mut row = ty1 as usize;
    while h > 0 {
        h -= 1;
        let syi = ((srcy >> 16) as usize).min(src.h.saturating_sub(1));
        let srow = &src.data[syi * src.w..syi * src.w + src.w];
        let mut srcx = basex;
        let drow = &mut dst[row * dst_w..row * dst_w + dst_w];
        for x in 0..w as usize {
            let sxi = ((srcx >> 16) as usize).min(src.w - 1);
            src_over(&mut drow[tx1 as usize + x], srow[sxi]);
            srcx = srcx.wrapping_add(ix as u32);
        }
        row += 1;
        srcy = srcy.wrapping_add(iy as u32);
    }
}

/// The image made smaller, to `size` rounded up: each pixel is the mean of
/// those it stands for. Returns the pixels, the width and the height.
pub fn shrink(img: &Image, size: (f64, f64)) -> (Vec<[u8; 4]>, usize, usize) {
    let (nw, nh) = (size.0.ceil().max(1.0) as usize, size.1.ceil().max(1.0) as usize);
    // For every pixel along one side the first one it stands for and the
    // weights of these; none outside of the image.
    let spans = |n: usize, size: f64, all: u32| -> Vec<(usize, Vec<f32>)> {
        let step = all as f64 / size;
        (0..n)
            .map(|i| {
                let a = (i as f64 * step).clamp(0.0, all as f64);
                let b = ((i + 1) as f64 * step).clamp(0.0, all as f64);
                let first = a.floor() as usize;
                let part = |p: usize| (b.min(p as f64 + 1.0) - a.max(p as f64)) / (b - a);
                let to = if b - a > 1e-6 { b.ceil() as usize } else { first };
                (first, (first..to).map(|p| part(p) as f32).collect())
            })
            .collect()
    };
    let (cols, rows) = (spans(nw, size.0, img.w), spans(nh, size.1, img.h));
    let mut px = vec![[0u8; 4]; nw * nh];
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let each = nh.div_ceil(threads);
    std::thread::scope(|s| {
        for (px, rows) in px.chunks_mut(nw * each).zip(rows.chunks(each)) {
            let cols = &cols;
            s.spawn(move || shrink_rows(img, px, cols, rows));
        }
    });
    (px, nw, nh)
}

fn shrink_rows(img: &Image, px: &mut [[u8; 4]], cols: &[(usize, Vec<f32>)], rows: &[(usize, Vec<f32>)]) {
    let w = img.w as usize;
    // A row of the image in the new width. Two rows of the result can need
    // the same one, where the first ends and the next begins.
    let mut last: (usize, Vec<[f32; 4]>) = (usize::MAX, vec![[0.0; 4]; cols.len()]);
    let mut sum = vec![[0f32; 4]; cols.len()];
    for (out, (first, weights)) in px.chunks_exact_mut(cols.len()).zip(rows) {
        sum.fill([0.0; 4]);
        for (i, wy) in weights.iter().enumerate() {
            if last.0 != first + i {
                last.0 = first + i;
                let row = &img.px[last.0 * w * 4..][..w * 4];
                for (to, (x, wx)) in last.1.iter_mut().zip(cols) {
                    *to = [0.0; 4];
                    for (c, wx) in row[x * 4..].chunks_exact(4).zip(wx) {
                        let c = premul([c[0], c[1], c[2], c[3]]);
                        for k in 0..4 {
                            to[k] += c[k] as f32 * wx;
                        }
                    }
                }
            }
            for (s, l) in sum.iter_mut().zip(&last.1) {
                for k in 0..4 {
                    s[k] += l[k] * wy;
                }
            }
        }
        for (o, s) in out.iter_mut().zip(&sum) {
            *o = s.map(|v| (v + 0.5) as u8);
        }
    }
}

/// `QImage::scaled(w, h, IgnoreAspectRatio, FastTransformation)`. Qt 6.12
/// paints every fast pure-scale through the raster engine's
/// `qt_scale_image_32bit` (shrinks included — measured with coordinate-coded
/// images), onto a zero-filled image of `qRound(scale * size)`.
pub fn qimage_scaled_fast(src: &Px, nw: usize, nh: usize) -> (Vec<[u8; 4]>, usize, usize) {
    let (ws, hs) = (src.w, src.h);
    let (nw, nh) = (nw.max(1), nh.max(1));
    if (nw, nh) == (ws, hs) {
        return (src.data.to_vec(), ws, hs);
    }
    let m11 = nw as f64 / ws as f64;
    let m22 = nh as f64 / hs as f64;
    let wd = q_round(m11.abs() * ws as f64) as usize;
    let hd = q_round(m22.abs() * hs as f64) as usize;
    let mut out = vec![[0u8; 4]; wd * hd];
    if wd == 0 || hd == 0 {
        return (out, wd, hd);
    }
    let tw = q_round(ws as f64 * m11) as f64;
    let th = q_round(hs as f64 * m22) as f64;
    qt_scale_image_32(&mut out, wd, src, (0.0, 0.0, tw, th), (0.0, 0.0, ws as f64, hs as f64), (0, 0, wd as i64, hd as i64));
    (out, wd, hd)
}

/// The pixelated block `_paint_blur` draws: (x, y, w, h) clip, the image
/// position (sx, sy) and the block pixels (sw × sh). `None` when empty.
pub struct BlurBlock {
    pub sx: usize,
    pub sy: usize,
    pub sw: usize,
    pub sh: usize,
    pub px: Vec<[u8; 4]>,
}

pub fn blur_block(img: &Image, s: &Shape) -> Option<BlurBlock> {
    let x = round_int(s.x);
    let y = round_int(s.y);
    let w = 1.max(round_int(s.w));
    let h = 1.max(round_int(s.h));
    let (iw, ih) = (img.w as i64, img.h as i64);
    let sx = 0.max(x);
    let sy = 0.max(y);
    let sw = iw.min(x + w) - sx;
    let sh = ih.min(y + h) - sy;
    if sw <= 0 || sh <= 0 {
        return None;
    }
    let strength = s.strength.unwrap_or(4).clamp(1, 10);
    let block = 3.max(round_int(w.min(h) as f64 / (15 - strength) as f64));
    let (sx, sy, sw, sh) = (sx as usize, sy as usize, sw as usize, sh as usize);
    let mut region = Vec::with_capacity(sw * sh);
    for yy in sy..sy + sh {
        for xx in sx..sx + sw {
            region.push(premul(img.pixel(xx as u32, yy as u32)));
        }
    }
    let rp = Px { data: &region, w: sw, h: sh };
    let (small, smw, smh) = qimage_scaled_fast(&rp, 1.max(sw / block as usize), 1.max(sh / block as usize));
    let sp = Px { data: &small, w: smw, h: smh };
    let (big, bw, bh) = qimage_scaled_fast(&sp, sw, sh);
    debug_assert_eq!((bw, bh), (sw, sh));
    Some(BlurBlock { sx, sy, sw, sh, px: big })
}

pub fn premul(c: Rgba) -> [u8; 4] {
    if c[3] == 255 {
        return c;
    }
    let a = c[3] as u32;
    let m = |v: u8| ((v as u32 * a + 127) / 255) as u8;
    [m(c[0]), m(c[1]), m(c[2]), c[3]]
}

fn unpremul(c: [u8; 4]) -> Rgba {
    if c[3] == 255 || c[3] == 0 {
        return c;
    }
    let a = c[3] as u32;
    let m = |v: u8| ((v as u32 * 255 + a / 2) / a).min(255) as u8;
    [m(c[0]), m(c[1]), m(c[2]), c[3]]
}

// ============================================================ painter

#[derive(Clone)]
struct Pen {
    color: Rgba,
    width: f64,
    cap: ts::LineCap,
    join: ts::LineJoin,
    /// `dashPattern()` in pen-width units
    pattern: Option<Vec<f64>>,
}

impl Pen {
    /// `QPen(color, width)` / `QPen(color, width, style)`: square cap, bevel join.
    fn plain(color: Rgba, width: f64) -> Pen {
        Pen { color, width, cap: ts::LineCap::Square, join: ts::LineJoin::Bevel, pattern: None }
    }

    /// `setDashPattern(pattern)` / `Qt::DashLine` (pattern in pen-width units).
    fn dashed(mut self, pattern: &[f64]) -> Pen {
        self.pattern = Some(pattern.to_vec());
        self
    }

}

/// QPainter on a raster device: `ts` maps logical coordinates into the
/// pixmap, which shows the device region starting at `org`; `k` is the
/// uniform device scale (Qt's `txscale`) and `dev` the device size.
struct Painter<'a> {
    pm: &'a mut ts::Pixmap,
    ts: ts::Transform,
    k: f64,
    org: (f64, f64),
    dev: (i64, i64),
    /// What has been painted on, in pixels of the pixmap; may be larger.
    touched: Touched,
}

/// (left, top, right, bottom) of each thing painted.
type Touched = Vec<(i64, i64, i64, i64)>;

fn paint_of(c: Rgba) -> ts::Paint<'static> {
    let mut p = ts::Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}

fn poly_path(pts: &[(f64, f64)], close: bool) -> Option<ts::Path> {
    let mut pb = ts::PathBuilder::new();
    pb.move_to(pts[0].0 as f32, pts[0].1 as f32);
    for &(x, y) in &pts[1..] {
        pb.line_to(x as f32, y as f32);
    }
    if close {
        pb.close();
    }
    pb.finish()
}

/// `QRectVectorPath::set`
fn rect_pts(x: f64, y: f64, w: f64, h: f64) -> [(f64, f64); 4] {
    [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

const QT_PATH_KAPPA: f64 = 0.5522847498;

/// `qt_curves_for_arc(rect, 0, -360)`: the start point and four cubics.
fn ellipse_cubics(x: f64, y: f64, w: f64, h: f64) -> Option<((f64, f64), [[(f64, f64); 3]; 4])> {
    if w == 0.0 && h == 0.0 {
        return None; // QRectF::isNull
    }
    let (w2, h2) = (w / 2.0, h / 2.0);
    let (w2k, h2k) = (w2 * QT_PATH_KAPPA, h2 * QT_PATH_KAPPA);
    Some((
        (x + w, y + h2),
        [
            [(x + w, y + h2 + h2k), (x + w2 + w2k, y + h), (x + w2, y + h)],
            [(x + w2 - w2k, y + h), (x, y + h2 + h2k), (x, y + h2)],
            [(x, y + h2 - h2k), (x + w2 - w2k, y), (x + w2, y)],
            [(x + w2 + w2k, y), (x + w, y + h2 - h2k), (x + w, y + h2)],
        ],
    ))
}

fn cubics_path(start: (f64, f64), cubics: &[[(f64, f64); 3]]) -> Option<ts::Path> {
    let mut pb = ts::PathBuilder::new();
    pb.move_to(start.0 as f32, start.1 as f32);
    for c in cubics {
        pb.cubic_to(c[0].0 as f32, c[0].1 as f32, c[1].0 as f32, c[1].1 as f32, c[2].0 as f32, c[2].1 as f32);
    }
    pb.finish()
}

/// One cosmetic primitive in logical coordinates.
enum Prim<'a> {
    /// `drawLine`: caps at both ends
    Line(f64, f64, f64, f64),
    /// `drawPolygon` / `drawRect`: implicitly closed, no caps
    Polygon(&'a [(f64, f64)]),
    /// `drawEllipse`: a closed cubic subpath
    Cubics((f64, f64), &'a [[(f64, f64); 3]]),
}

impl Painter<'_> {
    /// `QRasterPaintEngine` sends `width × txscale <= 1` pens to `QCosmeticStroker`.
    fn fast_pen(&self, pen: &Pen) -> bool {
        pen.width * self.k <= 1.0
    }

    /// The pixels (x0, y0) to (x1, y1), and `by` around them, may be painted.
    fn touch(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, by: f64) {
        let (w, h) = (self.pm.width() as f64, self.pm.height() as f64);
        let at = |v: f64, all: f64| v.clamp(0.0, all) as i64;
        let new = (at((x0 - by).floor(), w), at((y0 - by).floor(), h), at((x1 + by).ceil(), w), at((y1 + by).ceil(), h));
        if new.0 < new.2 && new.1 < new.3 {
            self.touched.push(new);
        }
    }

    /// The same for `r`, which is yet to be placed on the pixmap.
    fn touch_rect(&mut self, r: ts::Rect, by: f64) {
        let mut at = [(r.left(), r.top()), (r.right(), r.top()), (r.right(), r.bottom()), (r.left(), r.bottom())].map(|(x, y)| ts::Point::from_xy(x, y));
        self.ts.map_points(&mut at);
        let ends = |v: [f32; 4]| (v.iter().copied().fold(f32::MAX, f32::min) as f64, v.iter().copied().fold(f32::MIN, f32::max) as f64);
        let ((x0, x1), (y0, y1)) = (ends(at.map(|p| p.x)), ends(at.map(|p| p.y)));
        self.touch(x0, y0, x1, y1, by * self.k + 2.0);
    }

    fn stroke(&mut self, path: Option<ts::Path>, pen: &Pen) {
        let Some(path) = path else {
            return;
        };
        // Its corners go no farther than this: see the limit below.
        self.touch_rect(path.bounds(), pen.width);
        let stroke = ts::Stroke {
            width: pen.width as f32,
            miter_limit: 2.0,
            line_cap: pen.cap,
            line_join: pen.join,
            dash: None,
        };
        self.pm.stroke_path(&path, &paint_of(pen.color), &stroke, self.ts, None);
    }

    fn fill(&mut self, path: Option<&ts::Path>, c: Rgba, rule: ts::FillRule) {
        if let Some(path) = path {
            self.touch_rect(path.bounds(), 0.0);
            self.pm.fill_path(path, &paint_of(c), rule, self.ts, None);
        }
    }

    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgba) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        if let Some(r) = ts::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            self.touch_rect(r, 0.0);
            self.pm.fill_rect(r, &paint_of(c), self.ts, None);
        }
    }

    fn cosmetic(&mut self, prim: Prim, pen: &Pen) {
        let k = self.k;
        let d = |x: f64, y: f64| (x * k, y * k);
        let mut all: Vec<(f64, f64)> = vec![];
        match &prim {
            Prim::Line(x1, y1, x2, y2) => all.extend([(*x1, *y1), (*x2, *y2)]),
            Prim::Polygon(pts) => all.extend(*pts),
            Prim::Cubics(st, cubics) => {
                all.push(*st);
                all.extend(cubics.iter().flatten());
            }
        }
        let ends = |v: &mut dyn Iterator<Item = f64>| v.fold((f64::MAX, f64::MIN), |e, v| (e.0.min(v), e.1.max(v)));
        let (x, y) = (ends(&mut all.iter().map(|p| p.0 * k - self.org.0)), ends(&mut all.iter().map(|p| p.1 * k - self.org.1)));
        self.touch(x.0, y.0, x.1, y.1, 3.0);
        let mut cs = Cosmetic::new(self, pen);
        match prim {
            Prim::Line(x1, y1, x2, y2) => {
                let ((a, b), (c, e)) = (d(x1, y1), d(x2, y2));
                cs.draw_line(a, b, c, e);
            }
            Prim::Polygon(pts) => {
                let dp: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| d(x, y)).collect();
                cs.draw_polygon(&dp);
            }
            Prim::Cubics(st, cubics) => {
                let mut p = d(st.0, st.1);
                cs.pattern_offset = 0;
                for c in cubics {
                    let (p2, p3, p4) = (d(c[0].0, c[0].1), d(c[1].0, c[1].1), d(c[2].0, c[2].1));
                    cs.render_cubic(p, p2, p3, p4);
                    p = p4;
                }
            }
        }
    }

    /// `QPaintEngineEx::stroke`: dashed pens go through `QDashStroker`
    /// (dashes as separate open subpaths, clipped to the device), then
    /// everything is stroked solid.
    fn stroke_els(&mut self, els: &[El], pen: &Pen) {
        match &pen.pattern {
            Some(pat) => {
                let inv = 1.0 / self.k;
                let clip = (0.0, 0.0, self.dev.0 as f64 * inv, self.dev.1 as f64 * inv);
                let polys = qt_dash(els, pat, if pen.width == 0.0 { 1.0 } else { pen.width }, 2.0, clip, 0.5 / self.k);
                let mut dash_els = Vec::new();
                for poly in &polys {
                    dash_els.push(El::M(poly[0].0, poly[0].1));
                    dash_els.extend(poly[1..].iter().map(|&(x, y)| El::L(x, y)));
                }
                self.stroke(els_path(&dash_els), pen);
            }
            None => self.stroke(els_path(els), pen),
        }
    }

    /// `drawLine`
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, pen: &Pen) {
        if self.fast_pen(pen) {
            self.cosmetic(Prim::Line(x1, y1, x2, y2), pen);
        } else {
            self.stroke_els(&[El::M(x1, y1), El::L(x2, y2)], pen);
        }
    }

    /// `drawPolygon` (OddEvenFill) with an optional brush.
    fn polygon(&mut self, pts: &[(f64, f64)], brush: Option<Rgba>, pen: &Pen) {
        if let Some(c) = brush {
            self.fill(poly_path(pts, true).as_ref(), c, ts::FillRule::EvenOdd);
        }
        if self.fast_pen(pen) {
            self.cosmetic(Prim::Polygon(pts), pen);
        } else {
            self.stroke_els(&closed_els(pts), pen);
        }
    }

    /// `drawRect` (no brush)
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, pen: &Pen) {
        let pts = rect_pts(x, y, w, h);
        if self.fast_pen(pen) {
            self.cosmetic(Prim::Polygon(&pts), pen);
        } else {
            self.stroke_els(&closed_els(&pts), pen);
        }
    }

    /// `drawEllipse(QRectF)`: normalized, Qt's four-cubic approximation.
    fn ellipse(&mut self, x: f64, y: f64, w: f64, h: f64, brush: Option<Rgba>, pen: &Pen) {
        let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
        let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
        let Some((st, cubics)) = ellipse_cubics(x, y, w, h) else {
            return;
        };
        if let Some(c) = brush {
            self.fill(cubics_path(st, &cubics).as_ref(), c, ts::FillRule::Winding);
        }
        if self.fast_pen(pen) {
            self.cosmetic(Prim::Cubics(st, &cubics), pen);
        } else {
            let mut els = vec![El::M(st.0, st.1)];
            els.extend(cubics.iter().map(|c| El::C([c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1])));
            self.stroke_els(&els, pen);
        }
    }
}

// ------------------------------------------------------------ QDashStroker

#[derive(Clone, Copy)]
enum El {
    M(f64, f64),
    L(f64, f64),
    C([f64; 6]),
}

/// A polygon as `QPaintEngineEx::stroke` feeds it: implicit close = a
/// final `lineTo` back to the start.
fn closed_els(pts: &[(f64, f64)]) -> Vec<El> {
    let mut v = vec![El::M(pts[0].0, pts[0].1)];
    v.extend(pts[1..].iter().map(|&(x, y)| El::L(x, y)));
    v.push(El::L(pts[0].0, pts[0].1));
    v
}

/// The path QStroker sees: a subpath ending where it started is closed
/// (`qt_stroke_side` joins its ends instead of capping them).
fn els_path(els: &[El]) -> Option<ts::Path> {
    let mut pb = ts::PathBuilder::new();
    let mut start = (f64::NAN, f64::NAN);
    let mut last = start;
    let close_if = |pb: &mut ts::PathBuilder, start: (f64, f64), last: (f64, f64)| {
        if start == last {
            pb.close();
        }
    };
    for e in els {
        match *e {
            El::M(x, y) => {
                close_if(&mut pb, start, last);
                pb.move_to(x as f32, y as f32);
                start = (x, y);
                last = (f64::NAN, f64::NAN);
            }
            El::L(x, y) => {
                pb.line_to(x as f32, y as f32);
                last = (x, y);
            }
            El::C(c) => {
                pb.cubic_to(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32, c[4] as f32, c[5] as f32);
                last = (c[4], c[5]);
            }
        }
    }
    close_if(&mut pb, start, last);
    pb.finish()
}

/// `QBezier::toPolygon(threshold)` (start point included).
fn bezier_polygon(b0: [f64; 8], threshold: f64) -> Vec<(f64, f64)> {
    let mut poly = vec![(b0[0], b0[1])];
    let mut stack = [[0.0f64; 8]; 10];
    let mut levels = [0i32; 10];
    stack[0] = b0;
    levels[0] = 9;
    let mut top: i64 = 0;
    while top >= 0 {
        let t = top as usize;
        let b = stack[t];
        let (x1, y1, x2, y2, x3, y3, x4, y4) = (b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]);
        let y4y1 = y4 - y1;
        let x4x1 = x4 - x1;
        let mut l = x4x1.abs() + y4y1.abs();
        let d;
        if l > 1.0 {
            d = (x4x1 * (y1 - y2) - y4y1 * (x1 - x2)).abs() + (x4x1 * (y1 - y3) - y4y1 * (x1 - x3)).abs();
        } else {
            d = (x1 - x2).abs() + (y1 - y2).abs() + (x1 - x3).abs() + (y1 - y3).abs();
            l = 1.0;
        }
        if d < threshold * l || levels[t] == 0 {
            poly.push((x4, y4));
            top -= 1;
        } else {
            let mid = |a: f64, b: f64| (a + b) * 0.5;
            let (m12x, m12y) = (mid(x1, x2), mid(y1, y2));
            let (m23x, m23y) = (mid(x2, x3), mid(y2, y3));
            let (m34x, m34y) = (mid(x3, x4), mid(y3, y4));
            let (aax, aay) = (mid(m12x, m23x), mid(m12y, m23y));
            let (bbx, bby) = (mid(m23x, m34x), mid(m23y, m34y));
            let (cx, cy) = (mid(aax, bbx), mid(aay, bby));
            stack[t + 1] = [x1, y1, m12x, m12y, aax, aay, cx, cy];
            stack[t] = [cx, cy, bbx, bby, m34x, m34y, x4, y4];
            levels[t] -= 1;
            levels[t + 1] = levels[t];
            top += 1;
        }
    }
    poly
}

fn line_rect_intersects_rect(p1: (f64, f64), p2: (f64, f64), tl: (f64, f64), br: (f64, f64)) -> bool {
    (p1.0 > tl.0 || p2.0 > tl.0) && (p1.0 < br.0 || p2.0 < br.0) && (p1.1 > tl.1 || p2.1 > tl.1) && (p1.1 < br.1 || p2.1 < br.1)
}

fn line_intersects_rect(mut p1: (f64, f64), mut p2: (f64, f64), tl: (f64, f64), br: (f64, f64)) -> bool {
    if !line_rect_intersects_rect(p1, p2, tl, br) {
        return false;
    }
    if p1.0 == p2.0 || p1.1 == p2.1 {
        return true;
    }
    if p1.1 > p2.1 {
        std::mem::swap(&mut p1, &mut p2);
    }
    let w = (p2.0 - p1.0, p2.1 - p1.1);
    let (u, v) = if p1.0 < p2.0 {
        ((tl.0 - p1.0, br.1 - p1.1), (br.0 - p1.0, tl.1 - p1.1))
    } else {
        ((tl.0 - p1.0, tl.1 - p1.1), (br.0 - p1.0, br.1 - p1.1))
    };
    let val1 = u.0 * w.1 - u.1 * w.0;
    let val2 = v.0 * w.1 - v.1 * w.0;
    (val1 < 0.0 && val2 > 0.0) || (val1 > 0.0 && val2 < 0.0)
}

/// `QDashStroker::processCurrentSubpath` over every subpath: the dashes as
/// open polylines (consecutive pieces of one dash stay joined).
fn qt_dash(els: &[El], pattern: &[f64], width: f64, miter: f64, clip: (f64, f64, f64, f64), threshold: f64) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let dash_count = pattern.len().min(32);
    let mut dashes = [0.0f64; 32];
    let (mut longest, mut sum) = (0.0f64, 0.0f64);
    for i in 0..dash_count {
        dashes[i] = pattern[i].max(0.0) * width;
        sum += dashes[i];
        if dashes[i] > longest {
            longest = dashes[i];
        }
    }
    if sum.abs() <= 1e-12 {
        return out;
    }
    let inv_sum = 1.0 / sum;
    let dash_count = dash_count & !1;
    let padding = width.max(miter) * longest;
    let clip_tl = (clip.0 - padding, clip.1 - padding);
    let clip_br = (clip.0 + clip.2 + padding, clip.1 + clip.3 + padding);
    let clipping = clip.2 > 0.0 && clip.3 > 0.0;

    // split into subpaths, flattened the way QSubpathFlatIterator walks them
    let mut subpaths: Vec<Vec<(f64, f64)>> = Vec::new();
    for e in els {
        match *e {
            El::M(x, y) => subpaths.push(vec![(x, y)]),
            El::L(x, y) => subpaths.last_mut().expect("moveTo first").push((x, y)),
            El::C(c) => {
                let sp = subpaths.last_mut().expect("moveTo first");
                let &(x0, y0) = sp.last().unwrap();
                sp.extend(bezier_polygon([x0, y0, c[0], c[1], c[2], c[3], c[4], c[5]], threshold));
            }
        }
    }
    for pts in subpaths {
        let mut idash = 0usize;
        let mut pos = 0.0f64;
        let mut doffset = 0.0f64;
        while doffset >= dashes[idash] {
            doffset -= dashes[idash];
            idash += 1;
            if idash >= dash_count {
                idash = 0;
            }
        }
        let mut estart = 0.0f64;
        let mut prev = pts[0];
        if !(prev.0.is_finite() && prev.1.is_finite()) {
            continue;
        }
        let mut move_to_pos = prev;
        let mut has_move_to = false;
        for &e in &pts[1..] {
            if !(e.0.is_finite() && e.1.is_finite()) {
                continue;
            }
            let (cx1, cy1, cx2, cy2) = (prev.0, prev.1, e.0, e.1);
            let mut elen = (cx2 - cx1).hypot(cy2 - cy1);
            let estop = estart + elen;
            let mut done = pos >= estop;
            let clip_it = clipping && !line_intersects_rect(prev, e, clip_tl, clip_br);
            let skip_dashing = elen * inv_sum > 10000.0;
            let mut max_dashes = dash_count as i64;
            if skip_dashing || clip_it {
                elen -= (elen * inv_sum).floor() * sum;
                while !done {
                    let dpos = (pos + dashes[idash]) - (doffset + estart);
                    if dpos > elen {
                        doffset = dashes[idash] - (dpos - elen);
                        pos = estop;
                        done = true;
                    } else {
                        max_dashes -= 1;
                        pos = if max_dashes > 0 { dpos + estart } else { estop };
                        done = pos >= estop;
                        idash += 1;
                        if idash >= dash_count {
                            idash = 0;
                        }
                        doffset = 0.0;
                    }
                }
                if clip_it {
                    has_move_to = false;
                } else {
                    if !has_move_to {
                        out.push(vec![move_to_pos]);
                        has_move_to = true;
                    }
                    out.last_mut().unwrap().push(e);
                }
                move_to_pos = e;
            }
            while !done {
                let has_offset = doffset > 0.0;
                let even_dash = idash & 1 == 0;
                let dpos = (pos + dashes[idash]) - (doffset + estart);
                let p2;
                if dpos > elen {
                    doffset = dashes[idash] - (dpos - elen);
                    pos = estop;
                    done = true;
                    p2 = (cx2, cy2);
                } else {
                    let t = dpos / elen;
                    p2 = (cx1 + (cx2 - cx1) * t, cy1 + (cy2 - cy1) * t);
                    pos = dpos + estart;
                    done = pos >= estop;
                    idash += 1;
                    if idash >= dash_count {
                        idash = 0;
                    }
                    doffset = 0.0;
                }
                if even_dash {
                    let line_to_pos = p2;
                    if !clipping || line_rect_intersects_rect(move_to_pos, line_to_pos, clip_tl, clip_br) {
                        if !has_offset || !has_move_to {
                            out.push(vec![move_to_pos]);
                            has_move_to = true;
                        }
                        out.last_mut().unwrap().push(line_to_pos);
                    } else {
                        has_move_to = false;
                    }
                    move_to_pos = line_to_pos;
                } else {
                    move_to_pos = p2;
                }
            }
            estart = estop;
            prev = e;
        }
    }
    out
}

// ------------------------------------------------------------ QCosmeticStroker

/// qdrawhelper `BYTE_MUL` on one channel.
fn byte_mul(x: u8, a: u32) -> u8 {
    let t = x as u32 * a;
    (((t + (t >> 8) + 0x80) >> 8) & 0xff) as u8
}

const CAP_BEGIN: i32 = 1;
const CAP_END: i32 = 2;

/// Port of `qcosmeticstroker.cpp` (anti-aliased, `drawPixelARGB32`).
struct Cosmetic<'a> {
    px: &'a mut [u8],
    pw: i64,
    org: (i64, i64),
    /// inclusive device clip
    clip: (i64, i64, i64, i64),
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
    color: [u8; 4],
    opacity: i64,
    pattern: Vec<i64>,
    rpattern: Vec<i64>,
    pattern_len: i64,
    pattern_offset: i64,
    draw_caps: bool,
}

impl<'a> Cosmetic<'a> {
    fn new(p: &'a mut Painter, pen: &Pen) -> Cosmetic<'a> {
        let (dw, dh) = p.dev;
        let org = (p.org.0 as i64, p.org.1 as i64);
        let (pw, ph) = (p.pm.width() as i64, p.pm.height() as i64);
        // device rect ∩ the pixmap's window onto it
        let clip = (org.0.max(0), org.1.max(0), (org.0 + pw).min(dw) - 1, (org.1 + ph).min(dh) - 1);
        let (mut pattern, mut rpattern, mut pattern_len) = (Vec::new(), Vec::new(), 0);
        if let Some(pat) = pen.pattern.as_ref().filter(|v| !v.is_empty() && v.len() <= 1024) {
            for v in pat {
                pattern_len += ((v * 64.0) as i64).clamp(1, 65536);
                pattern.push(pattern_len);
            }
            pattern_len = 0;
            for v in pat.iter().rev() {
                pattern_len += ((v * 64.0) as i64).clamp(1, 65536);
                rpattern.push(pattern_len);
            }
        }
        let opacity = if pen.width == 0.0 { 256 } else { ((256.0 * pen.width * p.k) as i64).clamp(0, 256) };
        let c = premul(pen.color);
        Cosmetic {
            px: p.pm.data_mut(),
            pw,
            org,
            clip,
            xmin: -1.0,
            xmax: (dw - 1) as f64 + 2.0,
            ymin: -1.0,
            ymax: (dh - 1) as f64 + 2.0,
            color: c,
            opacity,
            pattern,
            rpattern,
            pattern_len,
            pattern_offset: 0,
            draw_caps: pen.cap != ts::LineCap::Butt,
        }
    }

    fn dashed(&self) -> bool {
        self.pattern_len > 0
    }

    fn draw_pixel(&mut self, x: i64, y: i64, coverage: i64) {
        let (cx0, cy0, cx1, cy1) = self.clip;
        if x < cx0 || x > cx1 || y < cy0 || y > cy1 {
            return;
        }
        let a = ((coverage * self.opacity) >> 8) as u32;
        let i = (((y - self.org.1) * self.pw + (x - self.org.0)) * 4) as usize;
        let c = [byte_mul(self.color[0], a), byte_mul(self.color[1], a), byte_mul(self.color[2], a), byte_mul(self.color[3], a)];
        let ia = 255 - c[3] as u32;
        for ch in 0..4 {
            self.px[i + ch] = c[ch].wrapping_add(byte_mul(self.px[i + ch], ia));
        }
    }

    /// `clipLine`: true when the line lies wholly outside.
    fn clip_line(&self, x1: &mut f64, y1: &mut f64, x2: &mut f64, y2: &mut f64) -> bool {
        if !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite()) {
            return true;
        }
        let (xmin, xmax, ymin, ymax) = (self.xmin, self.xmax, self.ymin, self.ymax);
        if *x1 < xmin {
            if *x2 <= xmin {
                return true;
            }
            *y1 += (*y2 - *y1) / (*x2 - *x1) * (xmin - *x1);
            *x1 = xmin;
        } else if *x1 > xmax {
            if *x2 >= xmax {
                return true;
            }
            *y1 += (*y2 - *y1) / (*x2 - *x1) * (xmax - *x1);
            *x1 = xmax;
        }
        if *x2 < xmin {
            *y2 += (*y2 - *y1) / (*x2 - *x1) * (xmin - *x2);
            *x2 = xmin;
        } else if *x2 > xmax {
            *y2 += (*y2 - *y1) / (*x2 - *x1) * (xmax - *x2);
            *x2 = xmax;
        }
        if *y1 < ymin {
            if *y2 <= ymin {
                return true;
            }
            *x1 += (*x2 - *x1) / (*y2 - *y1) * (ymin - *y1);
            *y1 = ymin;
        } else if *y1 > ymax {
            if *y2 >= ymax {
                return true;
            }
            *x1 += (*x2 - *x1) / (*y2 - *y1) * (ymax - *y1);
            *y1 = ymax;
        }
        if *y2 < ymin {
            *x2 += (*x2 - *x1) / (*y2 - *y1) * (ymin - *y2);
            *y2 = ymin;
        } else if *y2 > ymax {
            *x2 += (*x2 - *x1) / (*y2 - *y1) * (ymax - *y2);
            *y2 = ymax;
        }
        false
    }

    /// `QCosmeticStroker::drawLine`
    fn draw_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        if x1 == x2 && y1 == y2 {
            self.draw_pixel(x1.floor() as i64, y1.floor() as i64, 255);
            return;
        }
        self.pattern_offset = 0;
        let caps = if self.draw_caps { CAP_BEGIN | CAP_END } else { 0 };
        self.line_aa(x1, y1, x2, y2, caps);
    }

    /// `drawPath` on an implicitly closed polygon (no caps).
    fn draw_polygon(&mut self, pts: &[(f64, f64)]) {
        self.pattern_offset = 0;
        let mut p = pts[0];
        for &p2 in &pts[1..] {
            self.line_aa(p.0, p.1, p2.0, p2.1, 0);
            p = p2;
        }
        self.line_aa(p.0, p.1, pts[0].0, pts[0].1, 0);
    }

    fn render_cubic(&mut self, p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), p4: (f64, f64)) {
        let mut pts = [(0.0f64, 0.0f64); 3 * 6 + 4];
        pts[3] = p1;
        pts[2] = p2;
        pts[1] = p3;
        pts[0] = p4;
        self.cubic_subdivision(&mut pts, 0, 6);
    }

    fn cubic_subdivision(&mut self, pts: &mut [(f64, f64)], at: usize, level: i32) {
        if level > 0 {
            let p = &pts[at..];
            let dx = p[3].0 - p[0].0;
            let dy = p[3].1 - p[0].1;
            let len = 0.25 * (dx.abs() + dy.abs());
            if (dx * (p[0].1 - p[2].1) - dy * (p[0].0 - p[2].0)).abs() >= len || (dx * (p[0].1 - p[1].1) - dy * (p[0].0 - p[1].0)).abs() >= len {
                split_cubic(&mut pts[at..]);
                self.cubic_subdivision(pts, at + 3, level - 1);
                self.cubic_subdivision(pts, at, level - 1);
                return;
            }
        }
        let p = &pts[at..];
        let (a, b) = (p[3], p[0]);
        self.line_aa(a.0, a.1, b.0, b.1, 0);
    }

    /// `drawLineAA<drawPixelARGB32, Dasher|NoDasher>`
    fn line_aa(&mut self, mut rx1: f64, mut ry1: f64, mut rx2: f64, mut ry2: f64, mut caps: i32) {
        if self.clip_line(&mut rx1, &mut ry1, &mut rx2, &mut ry2) {
            return;
        }
        let f26 = |v: f64| (v * 64.0) as i64;
        let (mut x1, mut y1, mut x2, mut y2) = (f26(rx1), f26(ry1), f26(rx2), f26(ry2));
        let (dx, dy) = (x2 - x1, y2 - y1);
        let swap_caps = |c: i32| ((c & CAP_BEGIN) << 1) | ((c & CAP_END) >> 1);
        let vertical = dx.abs() < dy.abs();
        if !vertical && dx == 0 {
            return;
        }
        // Run along the major axis `m` with the minor coordinate `n`.
        let (m1, m2, n1, inc, swapped);
        if vertical {
            inc = dx * 65536 / dy;
            swapped = y1 > y2;
            if swapped {
                std::mem::swap(&mut y1, &mut y2);
                std::mem::swap(&mut x1, &mut x2);
                caps = swap_caps(caps);
            }
            (m1, m2, n1) = (y1, y2, x1);
        } else {
            inc = dy * 65536 / dx;
            swapped = x1 > x2;
            if swapped {
                std::mem::swap(&mut x1, &mut x2);
                std::mem::swap(&mut y1, &mut y2);
                caps = swap_caps(caps);
            }
            (m1, m2, n1) = (x1, x2, y1);
        }
        let (mut m1, mut m2) = (m1, m2);
        let mut n = (n1 - 32) * (1 << 10);
        n -= (((m1 & 63) - 32) * inc) >> 6;
        if caps & CAP_BEGIN != 0 {
            m1 -= 32;
            n -= inc >> 1;
        }
        if caps & CAP_END != 0 {
            m2 += 32;
        }
        let mut dash = if self.dashed() { Some(Dasher::new(self, swapped, m1, m2)) } else { None };
        let on = |d: &Option<Dasher>| d.as_ref().is_none_or(|d| d.on());
        let mut m = m1 >> 6;
        let ms = m2 >> 6;
        let (alpha_start, alpha_end) = if m == ms { (m2 - m1, 0) } else { (64 - (m1 & 63), m2 & 63) };
        let plot = |s: &mut Cosmetic, m: i64, n: i64, scale: i64| {
            let alpha = (n >> 8) & 0xff;
            let (a0, a1) = if scale < 0 { (255 - alpha, alpha) } else { ((255 - alpha) * scale >> 6, alpha * scale >> 6) };
            if vertical {
                s.draw_pixel(n >> 16, m, a0);
                s.draw_pixel((n >> 16) + 1, m, a1);
            } else {
                s.draw_pixel(m, n >> 16, a0);
                s.draw_pixel(m, (n >> 16) + 1, a1);
            }
        };
        if on(&dash) {
            plot(self, m, n, alpha_start);
        }
        if let Some(d) = dash.as_mut() {
            d.adjust(self);
        }
        n += inc;
        m += 1;
        while m < ms {
            if on(&dash) {
                plot(self, m, n, -1);
            }
            if let Some(d) = dash.as_mut() {
                d.adjust(self);
            }
            n += inc;
            m += 1;
        }
        if alpha_end != 0 && on(&dash) {
            plot(self, m, n, alpha_end);
        }
    }
}

fn split_cubic(p: &mut [(f64, f64)]) {
    let half = 0.5;
    p[6].0 = p[3].0;
    let c = p[1].0;
    let d = p[2].0;
    let a = (p[0].0 + c) * half;
    p[1].0 = a;
    let b = (p[3].0 + d) * half;
    p[5].0 = b;
    let c = (c + d) * half;
    let a = (a + c) * half;
    p[2].0 = a;
    let b = (b + c) * half;
    p[4].0 = b;
    p[3].0 = (a + b) * half;

    p[6].1 = p[3].1;
    let c = p[1].1;
    let d = p[2].1;
    let a = (p[0].1 + c) * half;
    p[1].1 = a;
    let b = (p[3].1 + d) * half;
    p[5].1 = b;
    let c = (c + d) * half;
    let a = (a + c) * half;
    p[2].1 = a;
    let b = (b + c) * half;
    p[4].1 = b;
    p[3].1 = (a + b) * half;
}

struct Dasher {
    reverse: bool,
    offset: i64,
    index: usize,
    dash_on: usize,
}

impl Dasher {
    fn new(s: &mut Cosmetic, reverse: bool, start: i64, stop: i64) -> Dasher {
        let delta = stop - start;
        let (mut offset, dash_on) = if reverse {
            (s.pattern_len - s.pattern_offset - delta - ((start & 63) - 32), 0)
        } else {
            (s.pattern_offset - ((start & 63) - 32), 1)
        };
        offset %= s.pattern_len;
        if offset < 0 {
            offset += s.pattern_len;
        }
        let pat = if reverse { &s.rpattern } else { &s.pattern };
        let mut index = 0;
        while index < pat.len() - 1 && offset >= pat[index] {
            index += 1;
        }
        s.pattern_offset += delta;
        s.pattern_offset %= s.pattern_len;
        Dasher { reverse, offset, index, dash_on }
    }

    fn on(&self) -> bool {
        (self.index + self.dash_on) & 1 == 1
    }

    fn adjust(&mut self, s: &Cosmetic) {
        let pat = if self.reverse { &s.rpattern } else { &s.pattern };
        self.offset += 64;
        if self.offset >= pat[self.index] {
            self.index = (self.index + 1) % pat.len();
        }
        self.offset %= s.pattern_len;
    }
}

// ============================================================ shapes

const WHITE: Rgba = [255, 255, 255, 255];

/// `_with_opacity`: QColor's 16-bit alpha math.
pub fn with_opacity(col: Rgba, s: &Shape, extra: f64) -> Rgba {
    let op = s.opacity.unwrap_or(1.0) * extra;
    if op >= 1.0 {
        return col;
    }
    let af = (col[3] as f64 * 257.0) / 65535.0;
    let nf = (af * op).clamp(0.0, 1.0);
    let n16 = q_round(nf * 65535.0);
    let a8 = ((n16 - (n16 >> 8) + 0x80) >> 8).clamp(0, 255) as u8;
    [col[0], col[1], col[2], a8]
}

/// `_stroke_pen`
fn stroke_pen(col: Rgba, w: f64, dash: Option<(f64, f64)>, cap: ts::LineCap, join: ts::LineJoin) -> Pen {
    let pen = Pen { color: col, width: w, cap, join, pattern: None };
    match dash {
        Some((on, off)) => {
            let u = w.max(1.0);
            pen.dashed(&[on / u, off / u])
        }
        None => pen,
    }
}

/// The dashes of a shape and the gaps between them, if it has any, in pixels
/// of the image. The ends of a dash reach into the gap, by the width of the
/// line in all: the gap grows with it.
fn dashes(s: &Shape) -> Option<(f64, f64)> {
    let w = s.width_or(2) as f64;
    s.is_dashed().then_some((16.0 + 0.8 * w, 8.0 + 1.6 * w))
}

fn round_pen(col: Rgba, w: f64, dash: Option<(f64, f64)>) -> Pen {
    stroke_pen(col, w, dash, ts::LineCap::Round, ts::LineJoin::Round)
}

struct Ctx<'a> {
    ed: &'a Editor,
    g: Option<&'a Glyphs>,
    /// `paintEvent` on screen (vs. the export)
    canvas: bool,
    /// device px per image px on screen (for the blur blit)
    k: f64,
    /// device origin of the view region
    view: (f64, f64),
}

/// `_draw_line_with_label_gap`
fn draw_line_with_label_gap(p: &mut Painter, x1: f64, y1: f64, x2: f64, y2: f64, gap_half: f64, pen: &Pen) {
    if gap_half <= 0.0 {
        p.line(x1, y1, x2, y2, pen);
        return;
    }
    let (dx, dy) = (x2 - x1, y2 - y1);
    let length = super::pymath::hypot(dx, dy);
    if length < 1.0 {
        return;
    }
    if gap_half * 2.2 >= length {
        p.line(x1, y1, x2, y2, pen);
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    p.line(x1, y1, mx - ux * gap_half, my - uy * gap_half, pen);
    p.line(mx + ux * gap_half, my + uy * gap_half, x2, y2, pen);
}

/// `_paint_shapes`; each item carries its index (for the label-edit check).
fn paint_shapes(p: &mut Painter, c: &Ctx, shapes: &[(Option<usize>, &Shape)], override_color: Option<Rgba>, extra_width: i64) {
    let ed = c.ed;
    for &(idx, shape) in shapes {
        let t = shape.kind;
        if t == Kind::Crop {
            let w = 1.0f64.max(1.5 / ed.scale.max(0.01));
            let pen = Pen::plain([255, 255, 255, 235], w).dashed(&[4.0, 2.0]);
            p.rect(shape.x, shape.y, shape.w, shape.h, &pen);
            continue;
        }
        let base = override_color.unwrap_or_else(|| shape.color_or_white());
        let w = (shape.width_or(2) + extra_width) as f64;
        let col = if override_color.is_none() { with_opacity(base, shape, 1.0) } else { base };
        match t {
            Kind::Text => paint_text(p, c, shape, col, override_color.is_some()),
            Kind::Arrow | Kind::DblArrow => paint_line_arrow(p, c, shape, col, w, extra_width, t == Kind::DblArrow),
            Kind::Line | Kind::Dash => {
                let pen = round_pen(col, w, dashes(shape));
                let gap = line_label_gap_half(shape, ed.font_size);
                draw_line_with_label_gap(p, shape.x1, shape.y1, shape.x2, shape.y2, gap, &pen);
            }
            Kind::Highlight => {
                if override_color.is_some() {
                    continue;
                }
                let col = with_opacity(base, shape, 0.3);
                p.line(shape.x1, shape.y1, shape.x2, shape.y2, &round_pen(col, (w * 3.0).max(10.0), None));
            }
            Kind::Rect => {
                let pen = stroke_pen(col, w, dashes(shape), ts::LineCap::Square, ts::LineJoin::Miter);
                p.rect(shape.x, shape.y, shape.w, shape.h, &pen);
            }
            Kind::Circle => {
                p.ellipse(shape.x, shape.y, shape.w, shape.h, None, &round_pen(col, w, dashes(shape)));
            }
            Kind::Badge => {
                if override_color.is_some() {
                    continue;
                }
                paint_badge(p, c, shape);
            }
            Kind::Blur => {
                if override_color.is_some() {
                    continue;
                }
                paint_blur(p, c, shape);
            }
            Kind::Crop => {}
        }
        if t != Kind::Text && shape.label_str().is_some() && !ed.is_editing_shape_label(idx) {
            paint_attached_label(p, c, shape, override_color);
        }
    }
}

/// `_paint_badge`
fn paint_badge(p: &mut Painter, c: &Ctx, s: &Shape) {
    let r = s.r_or_15();
    let (cx, cy) = (s.x, s.y);
    let col = with_opacity(s.color_or_white(), s, 1.0);
    p.ellipse(cx - r, cy - r, 2.0 * r, 2.0 * r, Some(col), &Pen::plain(WHITE, 2.0f64.max(r * 0.16)));
    let Some(g) = c.g else {
        return;
    };
    // drawText(QRectF(cx - r, cy - r, 2r, 2r), AlignCenter, n): the line box
    // (ascent + descent) and the advance are centred in the rect.
    let px = round_int(r * 1.15) as f64;
    let text = s.n.unwrap_or(1).to_string();
    let (asc, desc) = g.ascent_descent_f(px);
    let adv = g.advance_f(&text, px);
    let x = cx - r + (2.0 * r - adv) / 2.0;
    let baseline = cy - r + (2.0 * r - (asc + desc)) / 2.0 + asc;
    // drawText goes through CoreText glyph images: the baseline snaps to a
    // whole device pixel, x to a quarter pixel, and font smoothing
    // emboldens the outline (~0.65 px wider, measured against fillPath).
    let k = p.k;
    let (dx, dy) = (-p.org.0, -p.org.1);
    let bx = ((x * k + dx) * 4.0).floor() / 4.0;
    let by = q_round(baseline * k + dy) as f64;
    let path = g.text_path(&text, px, (bx - dx) / k, (by - dy) / k);
    p.fill(path.as_ref(), WHITE, ts::FillRule::Winding);
    let mut pen = Pen::plain(WHITE, 0.65 / k);
    pen.join = ts::LineJoin::Round;
    p.stroke(path, &pen);
}

/// `_paint_blur`: the source image pixelated inside the shape's rect.
fn paint_blur(p: &mut Painter, c: &Ctx, s: &Shape) {
    let Some(b) = blur_block(&c.ed.img, s) else {
        return;
    };
    if !c.canvas {
        // Export: a 1:1 blit at (sx, sy) — the block lies inside the clip.
        let w = p.pm.width() as usize;
        let data = p.pm.data_mut();
        for yy in 0..b.sh {
            for xx in 0..b.sw {
                let i = ((b.sy + yy) * w + b.sx + xx) * 4;
                let mut d = [data[i], data[i + 1], data[i + 2], data[i + 3]];
                src_over(&mut d, b.px[yy * b.sw + xx]);
                data[i..i + 4].copy_from_slice(&d);
            }
        }
        return;
    }
    // Canvas: the block is scaled onto the screen (nearest), clipped to the
    // shape's integer rect.
    let k = c.k;
    let (vx, vy) = c.view;
    let x = round_int(s.x) as f64;
    let y = round_int(s.y) as f64;
    let w = 1.max(round_int(s.w)) as f64;
    let h = 1.max(round_int(s.h)) as f64;
    let (pw, ph) = (p.pm.width() as i64, p.pm.height() as i64);
    let cl = q_round(x * k - vx).max(0);
    let ct = q_round(y * k - vy).max(0);
    let cr = q_round((x + w) * k - vx).min(pw);
    let cb = q_round((y + h) * k - vy).min(ph);
    if cr <= cl || cb <= ct {
        return;
    }
    p.touch(cl as f64, ct as f64, cr as f64, cb as f64, 0.0);
    let src = Px { data: &b.px, w: b.sw, h: b.sh };
    let target = (b.sx as f64 * k - vx, b.sy as f64 * k - vy, b.sw as f64 * k, b.sh as f64 * k);
    let pwu = pw as usize;
    let dst: &mut [[u8; 4]] = bytemuck_cast(p.pm.data_mut());
    qt_scale_image_32(dst, pwu, &src, target, (0.0, 0.0, b.sw as f64, b.sh as f64), (cl, ct, cr - cl, cb - ct));
}

fn bytemuck_cast(data: &mut [u8]) -> &mut [[u8; 4]] {
    let n = data.len() / 4;
    // SAFETY: [u8; 4] has alignment 1 and the length is a multiple of 4.
    unsafe { std::slice::from_raw_parts_mut(data.as_mut_ptr() as *mut [u8; 4], n) }
}

/// `_paint_attached_label`
fn paint_attached_label(p: &mut Painter, c: &Ctx, s: &Shape, override_color: Option<Rgba>) {
    let Some(label) = s.label_str() else {
        return;
    };
    let Some(g) = c.g else {
        return;
    };
    let col = override_color.unwrap_or_else(|| with_opacity(s.color_or_white(), s, 1.0));
    let fs = s.label_font_size.unwrap_or(c.ed.font_size) as f64;
    let tw = g.advance(label, fs) as f64;
    let (cx, cy, angle) = if s.kind.is_line() {
        ((s.x1 + s.x2) / 2.0, (s.y1 + s.y2) / 2.0, label_angle_for_line(s.x1, s.y1, s.x2, s.y2))
    } else if matches!(s.kind, Kind::Rect | Kind::Circle) {
        (s.x + s.w / 2.0, s.y + s.h / 2.0, 0.0)
    } else {
        return;
    };
    let saved = p.ts;
    p.ts = p.ts.pre_translate(cx as f32, cy as f32);
    if angle != 0.0 {
        p.ts = p.ts.pre_concat(ts::Transform::from_rotate(angle.to_degrees() as f32));
    }
    let path = g.text_path(label, fs, -tw / 2.0, g.ascent(fs) as f64 / 2.0);
    if override_color.is_some() {
        p.stroke(path, &round_pen(col, halo(fs), None));
    } else {
        p.fill(path.as_ref(), col, ts::FillRule::Winding);
    }
    p.ts = saved;
}

/// `_paint_line_arrow`
fn paint_line_arrow(p: &mut Painter, c: &Ctx, s: &Shape, col: Rgba, w: f64, extra_width: i64, double: bool) {
    let (x1, y1, x2, y2) = (s.x1, s.y1, s.x2, s.y2);
    let length = super::pymath::hypot(x2 - x1, y2 - y1);
    if length < 1.0 {
        return;
    }
    let angle = (y2 - y1).atan2(x2 - x1);
    let arrow_len = 12.0f64.max(s.width_or(2) as f64 * 4.0);
    let arrow_ang = std::f64::consts::PI / 6.0;
    let (sx, sy, ex, ey);
    let tips: Vec<(f64, f64, f64)>;
    if double {
        let inset = arrow_len * 0.6;
        sx = x1 + inset * angle.cos();
        sy = y1 + inset * angle.sin();
        ex = x2 - inset * angle.cos();
        ey = y2 - inset * angle.sin();
        tips = vec![(x2, y2, angle), (x1, y1, angle + std::f64::consts::PI)];
    } else {
        sx = x1;
        sy = y1;
        ex = x2 - arrow_len * 0.6 * angle.cos();
        ey = y2 - arrow_len * 0.6 * angle.sin();
        tips = vec![(x2, y2, angle)];
    }
    let pen = round_pen(col, w, dashes(s));
    let gap = line_label_gap_half(s, c.ed.font_size);
    draw_line_with_label_gap(p, sx, sy, ex, ey, gap, &pen);
    let head = Pen::plain(col, 1.max(extra_width) as f64);
    for (tx, ty, ang) in tips {
        let pts = [
            (tx, ty),
            (tx - arrow_len * (ang - arrow_ang).cos(), ty - arrow_len * (ang - arrow_ang).sin()),
            (tx - arrow_len * (ang + arrow_ang).cos(), ty - arrow_len * (ang + arrow_ang).sin()),
        ];
        p.polygon(&pts, Some(col), &head);
    }
}

/// The width of the line around letters of the size `fs`, half of it outside.
fn halo(fs: f64) -> f64 {
    (fs * 0.22).max(3.0)
}

/// `_paint_text` (always called with a colour, so it strokes the glyphs).
fn paint_text(p: &mut Painter, c: &Ctx, s: &Shape, col: Rgba, outline: bool) {
    let Some(g) = c.g else {
        return;
    };
    let fs = s.font_size.unwrap_or(20) as f64;
    let baseline = s.y + g.ascent(fs) as f64;
    let path = g.text_path(s.text.as_deref().unwrap_or(""), fs, s.x, baseline);
    if outline {
        p.stroke(path, &round_pen(col, halo(fs), None));
    } else {
        p.fill(path.as_ref(), col, ts::FillRule::Winding);
    }
}

/// `_frame_pen`: for the frames of the selection and the crop, which look the
/// same at every zoom.
fn frame_pen(col: Rgba, inv: f64) -> Pen {
    Pen::plain(col, 1.5 * inv).dashed(&[5.0 / 1.5, 4.0 / 1.5])
}

/// `_paint_selection`
fn paint_selection(p: &mut Painter, ed: &Editor, g: Option<&Glyphs>, s: &Shape) {
    let (x, y, mut w, mut h) = shape_bounds(s);
    let inv = 1.0 / ed.scale.max(0.01);
    // The frame would hide the lines of these; their handles say enough.
    if !s.kind.is_line() && s.kind != Kind::Rect {
        if let (Kind::Text, Some(g)) = (s.kind, g) {
            let fs = s.font_size.unwrap_or(20) as f64;
            let (up, down) = g.ascent_descent_f(fs);
            (w, h) = (g.advance_f(s.text.as_deref().unwrap_or(""), fs), up + down);
        }
        let pad = if matches!(s.kind, Kind::Text | Kind::Badge) { 5.0 * inv } else { 0.0 };
        p.rect(x - pad, y - pad, w.max(1.0) + 2.0 * pad, h.max(1.0) + 2.0 * pad, &frame_pen(parse_color("#50beff").unwrap(), inv));
    }
    let pts = control_points(s);
    if pts.is_empty() {
        return;
    }
    let r = 6.0 * inv;
    let hp = Pen::plain(parse_color("#2c8cff").unwrap(), 1.8 * inv);
    for (_, hx, hy) in pts {
        p.ellipse(hx - r, hy - r, 2.0 * r, 2.0 * r, Some(WHITE), &hp);
    }
}

/// `_paint_crop_overlay`: what the crop leaves out, (x, y, w, h) in the image,
/// is painted over with [`CROP_DIM`]...
pub fn outside_crop(ed: &Editor) -> Vec<(f64, f64, f64, f64)> {
    let Some(c) = ed.crop.as_ref().filter(|_| !ed.exporting) else {
        return vec![];
    };
    let (iw, ih) = ed.img_size();
    let all = [(0.0, 0.0, iw, c.y), (0.0, c.y + c.h, iw, ih - c.y - c.h), (0.0, c.y, c.x, c.h), (c.x + c.w, c.y, iw - c.x - c.w, c.h)];
    all.into_iter().filter(|r| r.2 > 0.0 && r.3 > 0.0).collect()
}

pub const CROP_DIM: Rgba = [0, 0, 0, 128];

/// ...and the rest gets a frame.
fn paint_crop_frame(p: &mut Painter, ed: &Editor) {
    let Some(c) = &ed.crop else {
        return;
    };
    p.rect(c.x, c.y, c.w, c.h, &frame_pen([255, 255, 255, 235], 1.0 / ed.scale.max(0.01)));
}

// ============================================================ entry points

/// `_AnnotationCanvas.paintEvent` for the device-pixel region `view`
/// (x, y, w, h) of the canvas at `dpr` device px per logical px.
pub fn render_canvas(ed: &Editor, g: Option<&Glyphs>, dpr: f64, view: (i64, i64, u32, u32)) -> Option<ts::Pixmap> {
    let (vx, vy, vw, vh) = view;
    let mut pm = ts::Pixmap::new(vw.max(1), vh.max(1))?;
    let size = (ed.disp_w as f64 * dpr, ed.disp_h as f64 * dpr);
    if size.0 < ed.img.w as f64 {
        let (px, w, h) = shrink(&ed.img, size);
        for (y, to) in bytemuck_cast(pm.data_mut()).chunks_exact_mut(vw as usize).enumerate() {
            for (x, to) in to.iter_mut().enumerate() {
                let (x, y) = (vx + x as i64, vy + y as i64);
                if (0..w as i64).contains(&x) && (0..h as i64).contains(&y) {
                    *to = px[y as usize * w + x as usize];
                }
            }
        }
    } else {
        // drawPixmap(0, 0, disp_w, disp_h, orig): nearest scaling.
        let img = &ed.img;
        let src: Vec<[u8; 4]> = img.px.chunks_exact(4).map(|c| premul([c[0], c[1], c[2], c[3]])).collect();
        let sp = Px { data: &src, w: img.w as usize, h: img.h as usize };
        let target = (-(vx as f64), -(vy as f64), size.0, size.1);
        let dst = bytemuck_cast(pm.data_mut());
        qt_scale_image_32(dst, vw as usize, &sp, target, (0.0, 0.0, img.w as f64, img.h as f64), (0, 0, vw as i64, vh as i64));
    }
    paint_part(ed, g, dpr, &mut pm, (vx, vy), Part::Shapes);
    let mut p = Painter::on_canvas(ed, dpr, &mut pm, (vx, vy));
    for (x, y, w, h) in outside_crop(ed) {
        p.fill_rect(x, y, w, h, CROP_DIM);
    }
    paint_part(ed, g, dpr, &mut pm, (vx, vy), Part::Marks);
    Some(pm)
}

/// What is painted over the picture, from the back to the front. Between the
/// two goes [`CROP_DIM`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The shapes, also the one being drawn.
    Shapes,
    /// The frame of the crop, that of the selection, and its handles.
    Marks,
}

impl<'a> Painter<'a> {
    /// For a pixmap that shows the canvas from the device pixel `at` on.
    fn on_canvas(ed: &Editor, dpr: f64, pm: &'a mut ts::Pixmap, at: (i64, i64)) -> Painter<'a> {
        let k = dpr * ed.scale;
        let tsf = ts::Transform::from_row(k as f32, 0.0, 0.0, k as f32, -(at.0 as f32), -(at.1 as f32));
        let dev = (q_round(ed.disp_w as f64 * dpr), q_round(ed.disp_h as f64 * dpr));
        Painter { pm, ts: tsf, k, org: (at.0 as f64, at.1 as f64), dev, touched: vec![] }
    }
}

/// Paints one part of what is over the picture, and says where.
pub(super) fn paint_part(ed: &Editor, g: Option<&Glyphs>, dpr: f64, pm: &mut ts::Pixmap, at: (i64, i64), part: Part) -> Touched {
    let mut p = Painter::on_canvas(ed, dpr, pm, at);
    if part == Part::Marks {
        if !ed.exporting {
            paint_crop_frame(&mut p, ed);
            if let Some(s) = ed.sel_shape().filter(|_| ed.drawing.is_none()) {
                paint_selection(&mut p, ed, g, s);
            }
        }
        return p.touched;
    }
    let c = Ctx { ed, g, canvas: true, k: p.k, view: p.org };
    let visible: Vec<(Option<usize>, &Shape)> = ed
        .shapes
        .iter()
        .enumerate()
        .filter(|(i, s)| !ed.should_skip_text_shape_paint(*i, s))
        .map(|(i, s)| (Some(i), s))
        .collect();
    let outline: Vec<(Option<usize>, &Shape)> = visible.iter().copied().filter(|(_, s)| !s.kind.no_outline()).collect();
    paint_shapes(&mut p, &c, &outline, Some(WHITE), 2);
    if let Some(d) = &ed.drawing {
        if !d.kind.no_outline() {
            paint_shapes(&mut p, &c, &[(None, d)], Some(WHITE), 2);
        }
    }
    paint_shapes(&mut p, &c, &visible, None, 0);
    if let Some(d) = &ed.drawing {
        paint_shapes(&mut p, &c, &[(None, d)], None, 0);
    }
    p.touched
}

/// `_render_final_pixmap`: the annotated image (cropped), straight RGBA.
pub fn render_export(ed: &mut Editor, g: Option<&Glyphs>) -> Image {
    ed.commit_text_edit();
    let img = ed.img.clone();
    let mut pm = ts::Pixmap::new(img.w.max(1), img.h.max(1)).expect("image size");
    for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(img.px.chunks_exact(4)) {
        d.copy_from_slice(&premul([s[0], s[1], s[2], s[3]]));
    }
    {
        let c = Ctx { ed, g, canvas: false, k: 1.0, view: (0.0, 0.0) };
        let dev = (img.w as i64, img.h as i64);
        let mut p = Painter { pm: &mut pm, ts: ts::Transform::identity(), k: 1.0, org: (0.0, 0.0), dev, touched: vec![] };
        let all: Vec<(Option<usize>, &Shape)> = ed.shapes.iter().enumerate().map(|(i, s)| (Some(i), s)).collect();
        let outline: Vec<(Option<usize>, &Shape)> = all.iter().copied().filter(|(_, s)| !s.kind.no_outline()).collect();
        paint_shapes(&mut p, &c, &outline, Some(WHITE), 2);
        paint_shapes(&mut p, &c, &all, None, 0);
    }
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    // QPixmap::copy(rect): the rect ∩ the image; a crop wholly outside
    // (e.g. zero height on the bottom edge) intersects to a null QRect and
    // QImage::copy(QRect()) copies everything.
    let (x0, y0, cw, ch) = match &ed.crop {
        Some(c) => {
            let (rx, ry) = (round_int(c.x), round_int(c.y));
            let (rw, rh) = (1.max(round_int(c.w)), 1.max(round_int(c.h)));
            let (l, t) = (rx.max(0), ry.max(0));
            let (r, b) = ((rx + rw).min(w), (ry + rh).min(h));
            if r <= l || b <= t {
                (0, 0, w, h)
            } else {
                (l, t, r - l, b - t)
            }
        }
        None => (0, 0, w, h),
    };
    let data = pm.data();
    let mut px = vec![0u8; (cw * ch * 4) as usize];
    for yy in 0..ch {
        for xx in 0..cw {
            let (sx, sy) = (x0 + xx, y0 + yy);
            if sx < 0 || sy < 0 || sx >= w || sy >= h {
                continue;
            }
            let i = ((sy * w + sx) * 4) as usize;
            let o = ((yy * cw + xx) * 4) as usize;
            px[o..o + 4].copy_from_slice(&unpremul([data[i], data[i + 1], data[i + 2], data[i + 3]]));
        }
    }
    Image { w: cw as u32, h: ch as u32, px }
}

/// `_snapshot_png_dpi`
pub fn snapshot_png_dpi(capture_dpr: f64) -> i64 {
    72.max(round_int(72.0 * capture_dpr.max(1.0)))
}

/// `_save_snapshot_png`'s encoding: RGBA PNG with a pHYs chunk so viewers
/// show it at the on-screen size.
pub fn encode_png(img: &Image, capture_dpr: f64) -> Result<Vec<u8>, String> {
    let dpm = round_int(snapshot_png_dpi(capture_dpr) as f64 / 0.0254) as u32;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.w, img.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_pixel_dims(Some(png::PixelDimensions { xppu: dpm, yppu: dpm, unit: png::Unit::Meter }));
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.px).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Decode a PNG into straight RGBA (for test hooks and the parity harness).
pub fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let px: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..(w * h * 4) as usize].to_vec(),
        png::ColorType::Rgb => buf[..(w * h * 3) as usize].chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..(w * h * 2) as usize].chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => buf[..(w * h) as usize].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG not expanded".into()),
    };
    Ok(Image { w, h, px })
}

/// Parity probe: paints a JSON list of QPainter primitives (`line`,
/// `polygon`, `rect`, `ellipse`) onto an opaque white image — compared
/// against the same calls on a `QImage` by `tools/snapshot_prims.py`.
#[doc(hidden)]
pub fn render_prims(spec: &serde_json::Value, w: u32, h: u32, scale: f64) -> Image {
    let mut pm = ts::Pixmap::new(w, h).expect("size");
    pm.fill(ts::Color::WHITE);
    {
        let tsf = ts::Transform::from_scale(scale as f32, scale as f32);
        let mut p = Painter { pm: &mut pm, ts: tsf, k: scale, org: (0.0, 0.0), dev: (w as i64, h as i64), touched: vec![] };
        for it in spec.as_array().into_iter().flatten() {
            let f = |k: &str| it[k].as_f64().unwrap_or(0.0);
            let col = parse_color(it["color"].as_str().unwrap_or("#000000")).unwrap_or([0, 0, 0, 255]);
            let mut pen = Pen::plain(col, f("width"));
            if it["cap"] == "round" {
                pen.cap = ts::LineCap::Round;
                pen.join = ts::LineJoin::Round;
            }
            if let Some(d) = it["dash"].as_array() {
                pen = pen.dashed(&d.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>());
            }
            let brush = it["brush"].as_str().and_then(parse_color);
            let pts: Vec<(f64, f64)> = it["pts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| Some((v[0].as_f64()?, v[1].as_f64()?)))
                .collect();
            match it["kind"].as_str().unwrap_or("") {
                "line" => p.line(pts[0].0, pts[0].1, pts[1].0, pts[1].1, &pen),
                "polygon" => p.polygon(&pts, brush, &pen),
                "rect" => p.rect(f("x"), f("y"), f("w"), f("h"), &pen),
                "ellipse" => p.ellipse(f("x"), f("y"), f("w"), f("h"), brush, &pen),
                _ => {}
            }
        }
    }
    let px = pm.data().chunks_exact(4).flat_map(|c| unpremul([c[0], c[1], c[2], c[3]])).collect();
    Image { w, h, px }
}
