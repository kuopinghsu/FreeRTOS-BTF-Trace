//! Save as SVG (`MainWindow._on_save_svg`): the timeline viewport with the
//! CPU-load graph below it, as vector elements.
//!
//! Qt replays the scene onto a `QSvgGenerator`; here the egui shapes painted
//! for one frame are translated, so the file is what is on screen. Header,
//! size and text attributes follow Qt's output. Everything is cut to its clip
//! rectangle: geometrically where possible, since simple viewers (Qt's own
//! among them) ignore `clip-path`.
use egui::epaint::{ClippedShape, PathStroke, RectShape, TextShape};
use egui::{Color32, FontFamily, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use std::fmt::Write;

/// Shapes painted for one part of the page and the part's screen rectangle.
pub struct Area {
    pub rect: Rect,
    pub shapes: Vec<ClippedShape>,
}

/// Up to three decimals, no trailing zeros.
fn n(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// ` fill="#rrggbb"` and, unless opaque, ` fill-opacity="…"`.
fn paint(attr: &str, c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let mut s = format!(" {attr}=\"#{r:02x}{g:02x}{b:02x}\"");
    if a < 255 {
        let _ = write!(s, " {attr}-opacity=\"{}\"", n(f32::from(a) / 255.0));
    }
    s
}

/// Text or attribute content; characters XML 1.0 cannot hold are dropped.
fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
    o
}

/// CSS family list and weight for a viewer font family.
fn font(f: &FontFamily) -> (&'static str, u32) {
    const UI: &str = "Apple SD Gothic Neo, Malgun Gothic, Noto Sans CJK KR, NanumGothic, sans-serif";
    const MONO: &str = "Menlo, Consolas, DejaVu Sans Mono, monospace";
    match f {
        FontFamily::Monospace => (MONO, 400),
        FontFamily::Name(x) if &**x == crate::fonts::MONO_BOLD => (MONO, 700),
        FontFamily::Name(x) if &**x == crate::fonts::BOLD => (UI, 700),
        FontFamily::Name(x) if &**x == crate::fonts::SEMIBOLD => (UI, 600),
        _ => (UI, 400),
    }
}

struct Writer<'a> {
    out: String,
    clips: Vec<Rect>,
    /// Lines with one stroke, joined into a single `<path>`.
    run: Option<(Stroke, String)>,
    /// Screen → page.
    off: Vec2,
    /// Markup for a textured rectangle (an icon), sized 16 × 16.
    icon: &'a dyn Fn(&RectShape) -> Option<String>,
}

impl Writer<'_> {
    fn flush(&mut self) {
        if let Some((st, d)) = self.run.take() {
            let _ = writeln!(
                self.out,
                "<path d=\"{}\" fill=\"none\"{} stroke-width=\"{}\"/>",
                d.trim_end(),
                paint("stroke", st.color),
                n(st.width)
            );
        }
    }

    /// Writes an element, inside a clip group when it may cross `clip`.
    fn element(&mut self, clip: Rect, bounds: Rect, body: &str) {
        self.flush();
        if clip.contains_rect(bounds) {
            self.out.push_str(body);
            self.out.push('\n');
            return;
        }
        let id = self.clips.iter().position(|c| *c == clip).unwrap_or_else(|| {
            self.clips.push(clip);
            let r = clip.translate(self.off);
            let k = self.clips.len() - 1;
            let _ = writeln!(
                self.out,
                "<clipPath id=\"c{k}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>",
                n(r.left()),
                n(r.top()),
                n(r.width()),
                n(r.height())
            );
            k
        });
        let _ = writeln!(self.out, "<g clip-path=\"url(#c{id})\">{body}</g>");
    }

    fn line(&mut self, clip: Rect, [a, b]: [Pos2; 2], st: Stroke) {
        if st.width <= 0.0 || st.color == Color32::TRANSPARENT {
            return;
        }
        let (mut a, mut b) = (a, b);
        if a.x == b.x || a.y == b.y {
            // Axis-aligned: cut the ends (half the width may stick out).
            let c = clip.expand(st.width / 2.0);
            if a.x == b.x && c.x_range().contains(a.x) {
                a.y = a.y.clamp(clip.top(), clip.bottom());
                b.y = b.y.clamp(clip.top(), clip.bottom());
            } else if a.y == b.y && c.y_range().contains(a.y) {
                a.x = a.x.clamp(clip.left(), clip.right());
                b.x = b.x.clamp(clip.left(), clip.right());
            } else {
                return;
            }
            if a == b {
                return;
            }
        }
        let (p, q) = (a + self.off, b + self.off);
        let seg = format!("M{} {}L{} {} ", n(p.x), n(p.y), n(q.x), n(q.y));
        if clip.expand(st.width / 2.0).contains(a) && clip.expand(st.width / 2.0).contains(b) {
            match &mut self.run {
                Some((s, d)) if *s == st => d.push_str(&seg),
                _ => {
                    self.flush();
                    self.run = Some((st, seg));
                }
            }
        } else {
            let body = format!(
                "<path d=\"{}\" fill=\"none\"{} stroke-width=\"{}\"/>",
                seg.trim_end(),
                paint("stroke", st.color),
                n(st.width)
            );
            self.element(clip, Rect::from_two_pos(a, b).expand(st.width), &body);
        }
    }

    fn rect(&mut self, clip: Rect, r: &RectShape) {
        if r.brush.is_some() {
            if let Some(svg) = (self.icon)(r) {
                let p = r.rect.min + self.off;
                let body = format!("<g transform=\"translate({} {}) scale({})\">{svg}</g>", n(p.x), n(p.y), n(r.rect.width() / 16.0));
                self.element(clip, r.rect, &body);
            }
            return;
        }
        let filled = r.fill != Color32::TRANSPARENT;
        let stroked = r.stroke.width > 0.0 && r.stroke.color != Color32::TRANSPARENT;
        if !(filled || stroked) || !r.rect.is_positive() {
            return;
        }
        let radius = f32::from(r.corner_radius.nw);
        let mut box_ = r.rect;
        if !stroked && radius == 0.0 {
            box_ = box_.intersect(clip);
            if !box_.is_positive() {
                return;
            }
        }
        // SVG strokes are centred on the outline.
        let shift = match r.stroke_kind {
            _ if !stroked => 0.0,
            StrokeKind::Inside => -r.stroke.width / 2.0,
            StrokeKind::Middle => 0.0,
            StrokeKind::Outside => r.stroke.width / 2.0,
        };
        box_ = box_.expand(shift);
        let p = box_.min + self.off;
        let mut s = format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", n(p.x), n(p.y), n(box_.width()), n(box_.height()));
        if radius > 0.0 {
            let _ = write!(s, " rx=\"{}\"", n((radius + shift).max(0.0).min(box_.width().min(box_.height()) / 2.0)));
        }
        s += &if filled { paint("fill", r.fill) } else { " fill=\"none\"".into() };
        if stroked {
            s += &paint("stroke", r.stroke.color);
            let _ = write!(s, " stroke-width=\"{}\"", n(r.stroke.width));
        }
        s += "/>";
        self.element(clip, box_.expand(if stroked { r.stroke.width / 2.0 } else { 0.0 }), &s);
    }

    fn polygon(&mut self, clip: Rect, pts: &[Pos2], closed: bool, fill: Color32, st: &PathStroke) {
        if pts.len() < 2 {
            return;
        }
        let mut d = String::new();
        for (i, p) in pts.iter().enumerate() {
            let p = *p + self.off;
            let _ = write!(d, "{}{} {}", if i == 0 { 'M' } else { 'L' }, n(p.x), n(p.y));
        }
        if closed {
            d.push('Z');
        }
        let mut s = format!("<path d=\"{d}\"");
        s += &if fill != Color32::TRANSPARENT && closed { paint("fill", fill) } else { " fill=\"none\"".into() };
        if let (egui::epaint::ColorMode::Solid(c), true) = (&st.color, st.width > 0.0) {
            s += &paint("stroke", *c);
            let _ = write!(s, " stroke-width=\"{}\" stroke-linejoin=\"bevel\"", n(st.width));
        }
        s += "/>";
        self.element(clip, Rect::from_points(pts).expand(st.width / 2.0), &s);
    }

    fn text(&mut self, clip: Rect, t: &TextShape) {
        // Section of each character of the source text. (A glyph knows its own,
        // but epaint keeps that private; an added "…" counts as the last.)
        let job = &t.galley.job;
        let section_of: Vec<usize> = if job.sections.len() > 1 {
            job.text
                .char_indices()
                .map(|(b, _)| job.sections.iter().position(|s| b < s.byte_range.end.into()).unwrap_or(job.sections.len() - 1))
                .collect()
        } else {
            vec![]
        };
        let section = |k: usize| section_of.get(k).or(section_of.last()).copied().unwrap_or(0);
        // Turned text: written straight, then turned around its corner.
        let pivot = t.pos + self.off;
        let turned = if t.angle == 0.0 { String::new() } else { format!(" transform=\"rotate({} {} {})\"", n(t.angle.to_degrees()), n(pivot.x), n(pivot.y)) };
        let turn = egui::emath::Rot2::from_angle(t.angle);
        let mut first = 0;
        for row in &t.galley.rows {
            let gl = &row.row.glyphs;
            let base = first;
            first += gl.len() + usize::from(row.ends_with_newline);
            let mut i = 0;
            while i < gl.len() {
                // One element per section (they differ in font or colour).
                let sec = section(base + i);
                let j = (i..gl.len()).find(|k| section(base + k) != sec).unwrap_or(gl.len());
                let s: String = gl[i..j].iter().map(|g| g.chr).collect();
                let at = t.pos + row.pos.to_vec2() + gl[i].pos.to_vec2();
                let last = &gl[j - 1];
                let end = t.pos.x + row.pos.x + last.pos.x + last.advance_width;
                let Some(fmt) = job.sections.get(sec).map(|s| &s.format) else { return };
                i = j;
                if s.trim().is_empty() {
                    continue;
                }
                let mut c = fmt.color;
                if c == Color32::PLACEHOLDER {
                    c = t.fallback_color;
                }
                c = t.override_text_color.unwrap_or(c).gamma_multiply(t.opacity_factor);
                let (family, weight) = font(&fmt.font_id.family);
                let size = fmt.font_id.size;
                let bounds = Rect::from_min_max(Pos2::new(at.x, at.y - size), Pos2::new(end, at.y + size * 0.3));
                let bounds = bounds.translate(-t.pos.to_vec2()).rotate_bb(turn).translate(t.pos.to_vec2());
                if !bounds.intersects(clip) {
                    continue;
                }
                let p = at + self.off;
                let body = format!(
                    "<text x=\"{}\" y=\"{}\" font-family=\"{family}\" font-size=\"{}\" font-weight=\"{weight}\"{}{turned} xml:space=\"preserve\">{}</text>",
                    n(p.x),
                    n(p.y),
                    n(size),
                    paint("fill", c),
                    escape(&s)
                );
                self.element(clip, bounds, &body);
            }
        }
    }

    /// Triangles in the mean color of their corners. Without the soft edge:
    /// a viewer makes its own. Opaque ones, a little larger to leave no gaps,
    /// in a group that has the mesh's opacity.
    fn mesh(&mut self, clip: Rect, m: &egui::Mesh) {
        let alpha = m.vertices.iter().map(|v| v.color.a()).max().unwrap_or(0);
        if alpha == 0 || m.texture_id != egui::TextureId::default() {
            return;
        }
        let mut s = format!("<g opacity=\"{}\" stroke-width=\"0.5\" stroke-linejoin=\"round\">", n(f32::from(alpha) / 255.0));
        for t in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|i| &m.vertices[t[i] as usize]);
            if v.iter().any(|v| v.color.a() == 0) {
                continue;
            }
            let of = |k: usize| v.iter().map(|v| u32::from(v.color.to_srgba_unmultiplied()[k])).sum::<u32>() / 3;
            let c = format!("#{:02x}{:02x}{:02x}", of(0), of(1), of(2));
            let [a, b, d] = v.map(|v| v.pos + self.off);
            let _ = write!(s, "<path d=\"M{} {}L{} {}L{} {}Z\" fill=\"{c}\" stroke=\"{c}\"/>", n(a.x), n(a.y), n(b.x), n(b.y), n(d.x), n(d.y));
        }
        s += "</g>";
        self.element(clip, m.calc_bounds(), &s);
    }

    fn shape(&mut self, clip: Rect, s: &Shape) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| self.shape(clip, s)),
            Shape::LineSegment { points, stroke } => self.line(clip, *points, *stroke),
            Shape::Rect(r) if r.rect.expand(r.stroke.width).intersects(clip) => self.rect(clip, r),
            Shape::Circle(c) if c.visual_bounding_rect().intersects(clip) => {
                let p = c.center + self.off;
                let mut e = format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{}", n(p.x), n(p.y), n(c.radius), paint("fill", c.fill));
                if c.stroke.width > 0.0 {
                    e += &paint("stroke", c.stroke.color);
                    let _ = write!(e, " stroke-width=\"{}\"", n(c.stroke.width));
                }
                e += "/>";
                self.element(clip, c.visual_bounding_rect(), &e);
            }
            Shape::Path(p) if p.visual_bounding_rect().intersects(clip) => {
                self.polygon(clip, &p.points, p.closed, p.fill, &p.stroke);
            }
            Shape::Text(t) => self.text(clip, t),
            Shape::Mesh(m) if m.calc_bounds().intersects(clip) => self.mesh(clip, m),
            _ => {}
        }
    }
}

/// The SVG document: `areas` stacked from top to bottom.
pub fn document(areas: &[Area], title: &str, icon: &dyn Fn(&RectShape) -> Option<String>) -> String {
    let w = areas.iter().map(|a| a.rect.width()).fold(0.0, f32::max).round();
    let h: f32 = areas.iter().map(|a| a.rect.height()).sum::<f32>().round();
    let mut o = Writer { out: String::new(), clips: vec![], run: None, off: Vec2::ZERO, icon };
    let mut y = 0.0;
    for a in areas {
        o.off = Vec2::new(-a.rect.left(), y - a.rect.top());
        for s in &a.shapes {
            let clip = s.clip_rect.intersect(a.rect);
            if clip.is_positive() {
                o.shape(clip, &s.shape);
            }
        }
        o.flush();
        y += a.rect.height();
    }
    // QSvgGenerator: page size in millimetres at 72 dpi, view box in pixels.
    let mm = |px: f32| n(px * 25.4 / 72.0);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <svg width=\"{}mm\" height=\"{}mm\"\n viewBox=\"0 0 {} {}\"\n \
         xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.1\">\n\
         <title>{}</title>\n<desc>Generated by BTFViewer</desc>\n{}</svg>\n",
        mm(w),
        mm(h),
        n(w),
        n(h),
        escape(title),
        o.out
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Align2, FontId, StrokeKind};

    /// Paints with `f` headlessly and exports the 200 × 100 area at (10, 20).
    fn export(f: impl Fn(&egui::Painter)) -> String {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let area = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(200.0, 100.0));
        let mut out = String::new();
        // Fonts are ready from the second frame.
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let p = ui.painter_at(area);
                f(&p);
                let shapes = ui.ctx().graphics(|g| g.get(p.layer_id()).unwrap().all_entries().cloned().collect());
                out = document(&[Area { rect: area, shapes }], "BTF Timeline", &|_| Some("<path d=\"M0 0\"/>".into()));
            });
            out.textures_delta.clear(); // nothing is painted
        }
        out
    }

    #[test]
    fn page_and_offsets() {
        let s = export(|p| {
            p.rect_filled(Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(60.0, 40.0)), 0.0, Color32::RED);
        });
        assert!(s.contains("width=\"70.556mm\" height=\"35.278mm\"\n viewBox=\"0 0 200 100\""), "{s}");
        // Cut to the page and moved to its origin.
        assert!(s.contains("<rect x=\"0\" y=\"0\" width=\"50\" height=\"20\" fill=\"#ff0000\"/>"), "{s}");
        assert!(!s.contains("clip"));
    }

    #[test]
    fn dashes_join_and_lines_are_cut() {
        let s = export(|p| {
            let st = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 255, 128));
            p.extend(Shape::dashed_line(&[Pos2::new(20.0, 30.0), Pos2::new(20.0, 50.0)], st, 4.0, 2.0));
            p.line_segment([Pos2::new(0.0, 60.0), Pos2::new(500.0, 60.0)], Stroke::new(2.0, Color32::WHITE));
            p.line_segment([Pos2::new(0.0, 500.0), Pos2::new(500.0, 500.0)], Stroke::new(2.0, Color32::WHITE));
        });
        assert_eq!(s.matches("<path").count(), 2, "{s}");
        assert!(s.contains("stroke=\"#0000ff\" stroke-opacity=\"0.502\""), "{s}");
        assert!(s.contains("d=\"M0 40L200 40\""), "{s}");
    }

    #[test]
    fn text_is_escaped_and_clipped() {
        let s = export(|p| {
            p.text(Pos2::new(20.0, 40.0), Align2::LEFT_CENTER, "a & <b>\u{1}", FontId::monospace(11.0), Color32::WHITE);
            p.text(Pos2::new(205.0, 80.0), Align2::LEFT_CENTER, "sticks out", crate::notebook_dialog::bld(11.0), Color32::WHITE);
            p.text(Pos2::new(900.0, 80.0), Align2::LEFT_CENTER, "outside", FontId::monospace(11.0), Color32::WHITE);
        });
        assert!(s.contains("font-family=\"Menlo, "), "{s}");
        assert!(s.contains(">a &amp; &lt;b&gt;</text>"), "{s}");
        assert!(s.contains("<g clip-path=\"url(#c0)\"><text") && s.contains("font-weight=\"700\""), "{s}");
        assert!(!s.contains("outside"), "{s}");
    }

    #[test]
    fn inner_strokes_and_icons() {
        let s = export(|p| {
            let r = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(40.0, 20.0));
            p.rect_stroke(r, 10.0, Stroke::new(1.0, Color32::GREEN), StrokeKind::Inside);
            let mut icon = RectShape::filled(r, 0.0, Color32::WHITE);
            icon.brush = Some(std::sync::Arc::new(egui::epaint::Brush { fill_texture_id: Default::default(), uv: Rect::ZERO }));
            p.add(icon);
        });
        assert!(s.contains("<rect x=\"10.5\" y=\"10.5\" width=\"39\" height=\"19\" rx=\"9.5\" fill=\"none\" stroke=\"#00ff00\" stroke-width=\"1\"/>"), "{s}");
        assert!(s.contains("<g transform=\"translate(10 10) scale(2.5)\"><path d=\"M0 0\"/></g>"), "{s}");
    }
}
