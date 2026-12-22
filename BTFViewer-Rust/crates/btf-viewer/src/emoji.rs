//! Colour emoji the way Qt draws them on macOS.
//!
//! egui's text renderer has no colour-emoji support, but the Python app's
//! labels and tool buttons (🗑, ✨) fall back to the system *Apple Color
//! Emoji* font. Its glyphs are PNG bitmaps in the font's `sbix` table; they
//! are read at runtime from the user's own system font (nothing is bundled)
//! and drawn as textures at the size CoreText would use. Elsewhere, or if the
//! font is missing, [`draw`] returns `false` and callers paint a fallback.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

const FONT_PATHS: &[&str] = &["/System/Library/Fonts/Apple Color Emoji.ttc"];
/// Strike used for every draw: big enough for 2× displays at UI sizes.
const STRIKE_PPEM: u16 = 64;

struct Glyph {
    tex: TextureHandle,
    /// Image rect relative to the pen position on the baseline, in em units.
    rect_em: Rect,
    /// Horizontal advance in em units.
    advance_em: f32,
}

fn font_data() -> Option<&'static [u8]> {
    static DATA: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    DATA.get_or_init(|| FONT_PATHS.iter().find_map(|p| std::fs::read(p).ok())).as_deref()
}

/// Decodes a PNG to straight RGBA.
fn decode_png(data: &[u8]) -> Option<ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

fn load(ctx: &egui::Context, ch: char) -> Option<Glyph> {
    let data = font_data()?;
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let gid = face.glyph_index(ch)?;
    let img = face.glyph_raster_image(gid, STRIKE_PPEM)?;
    if img.format != ttf_parser::RasterImageFormat::PNG {
        return None;
    }
    let ci = decode_png(img.data)?;
    let ppem = img.pixels_per_em.max(1) as f32;
    let (iw, ih) = (ci.resolution()[0] as f32, ci.resolution()[1] as f32);
    // sbix origin offsets: left / bottom edge of the bitmap relative to the
    // glyph origin (y up).
    let x0 = img.x as f32 / ppem;
    let y_bottom = img.y as f32 / ppem;
    let rect_em = Rect::from_min_size(Pos2::new(x0, -(y_bottom + ih / ppem)), Vec2::new(iw / ppem, ih / ppem));
    let upem = face.units_per_em().max(1) as f32;
    let advance_em = face.glyph_hor_advance(gid).map(|a| a as f32 / upem).unwrap_or(iw / ppem);
    let tex = ctx.load_texture(format!("emoji-{:x}", ch as u32), ci, TextureOptions::LINEAR);
    Some(Glyph { tex, rect_em, advance_em })
}

fn with_glyph<R>(ctx: &egui::Context, ch: char, f: impl FnOnce(&Glyph) -> R) -> Option<R> {
    // The pictures belong to the context they were loaded in.
    type Cache = HashMap<char, Option<Arc<Glyph>>>;
    let id = egui::Id::unique("emoji pictures");
    let glyph = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).get(&ch).cloned()).unwrap_or_else(|| {
        let g = load(ctx, ch).map(Arc::new);
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).insert(ch, g.clone()));
        g
    });
    glyph.as_deref().map(f)
}

/// CoreText draws Apple Color Emoji larger than the font size at small
/// sizes. Measured for U+1F5D1 (`CTFontGetBoundingRectsForGlyphs`, advances,
/// ascent): (px, scale, drop below the baseline / px, extra advance).
const CT_SIZES: [(f32, f32, f32, f32); 4] = [(13.0, 1.25, 0.25, 4.0), (20.0, 1.1, 0.175, 3.0), (100.0, 1.0, 0.125, 0.0), (1000.0, 1.0, 0.125, 0.0)];

/// (scale, drop, extra advance) at `px`, interpolated between [`CT_SIZES`].
fn ct_metrics(px: f32) -> (f32, f32, f32) {
    let mut prev = CT_SIZES[0];
    if px <= prev.0 {
        return (prev.1, prev.2, prev.3);
    }
    for &cur in &CT_SIZES[1..] {
        if px <= cur.0 {
            let t = (px - prev.0) / (cur.0 - prev.0);
            let l = |a: f32, b: f32| a + (b - a) * t;
            return (l(prev.1, cur.1), l(prev.2, cur.2), l(prev.3, cur.3));
        }
        prev = cur;
    }
    (prev.1, prev.2, prev.3)
}

/// The emoji font's line ascent and descent at `px` (CoreText: ascent =
/// the drawn size, descent = 0.3125 × it).
pub fn line_metrics(px: f32) -> (f32, f32) {
    let (scale, _, _) = ct_metrics(px);
    (scale * px, 0.3125 * scale * px)
}

/// Advance width of `ch` at font size `px`, if the emoji font has it.
pub fn advance(ctx: &egui::Context, ch: char, px: f32) -> Option<f32> {
    let (_, _, extra) = ct_metrics(px);
    with_glyph(ctx, ch, |g| (g.advance_em * px + extra).round())
}

/// Draws `ch` at font size `px` with its pen at `origin` on the baseline,
/// at CoreText's size: a (scale × px) square whose bottom sits `drop` × px
/// below the baseline. Returns `false` (nothing drawn) when no emoji bitmap
/// is available.
pub fn draw(painter: &egui::Painter, ch: char, px: f32, origin: Pos2, tint: Color32) -> bool {
    let ctx = painter.ctx().clone();
    let (scale, drop, _) = ct_metrics(px);
    with_glyph(&ctx, ch, |g| {
        let size = g.rect_em.size() / g.rect_em.width().max(1e-3) * scale * px;
        let min = Pos2::new(origin.x + g.rect_em.min.x.max(0.0) * px, origin.y + drop * px - size.y);
        painter.image(g.tex.id(), Rect::from_min_size(min, size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    })
    .is_some()
}
