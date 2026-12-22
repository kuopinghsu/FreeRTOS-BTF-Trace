//! Mermaid diagrams in AI answers: in the chat, and larger in a window of
//! their own (`_MermaidZoomDialog`). `mermaid_to_svg` lays a diagram out;
//! its few shapes are painted here, sharp at any size.

use crate::ai_markdown::{diagram_links, Link, MdStyle};
use crate::notebook_dialog::{btn_w, label_h, qbtn_at, qt_scroll, reg, text_at};
use crate::theme::{hex, Tokens};
use btf_core::ai::report::mermaid::{mermaid_hit_regions, mermaid_link_targets, mermaid_to_svg, Hit};
use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use resvg::usvg::roxmltree::{Document, Node};
use std::sync::Arc;

enum Item {
    Box { rect: Rect, radius: f32, fill: Color32, stroke: Color32 },
    Line { ends: [Pos2; 2], width: f32, color: Color32, dash: Option<(f32, f32)> },
    Arrow(Vec<Pos2>, Color32),
    /// Centred on `at.x`, its baseline at `at.y`.
    Text { at: Pos2, px: f32, color: Color32, text: String },
}

/// A diagram in the units of its SVG.
struct Picture {
    size: Vec2,
    items: Vec<Item>,
    hits: Vec<Hit>,
}

impl Picture {
    fn read(source: &str, dark: bool) -> Option<Picture> {
        let svg = mermaid_to_svg(source, false, dark, "sans");
        let tree = Document::parse(&svg).ok()?;
        let num = |n: &Node, a: &str| n.attribute(a).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let color = |n: &Node, a: &str| n.attribute(a).and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok()).map_or(Color32::TRANSPARENT, hex);
        let pair = |s: &str, sep: char| s.split_once(sep).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)));
        let root = tree.root_element();
        let items = root.descendants().skip(1).filter_map(|n| {
            Some(match n.tag_name().name() {
                "rect" => Item::Box {
                    rect: Rect::from_min_size(Pos2::new(num(&n, "x"), num(&n, "y")), Vec2::new(num(&n, "width"), num(&n, "height"))),
                    radius: num(&n, "rx"),
                    fill: color(&n, "fill"),
                    stroke: color(&n, "stroke"),
                },
                "line" => Item::Line {
                    ends: [Pos2::new(num(&n, "x1"), num(&n, "y1")), Pos2::new(num(&n, "x2"), num(&n, "y2"))],
                    width: num(&n, "stroke-width").max(1.0),
                    color: color(&n, "stroke"),
                    dash: n.attribute("stroke-dasharray").and_then(|d| pair(d, ' ')),
                },
                "polygon" => {
                    let at = n.attribute("points")?.split(' ').filter_map(|p| pair(p, ','));
                    Item::Arrow(at.map(|(x, y)| Pos2::new(x, y)).collect(), color(&n, "fill"))
                }
                "text" => Item::Text {
                    at: Pos2::new(num(&n, "x"), num(&n, "y")),
                    px: num(&n, "font-size"),
                    color: color(&n, "fill"),
                    text: n.text().unwrap_or_default().to_string(),
                },
                _ => return None,
            })
        });
        Some(Picture { size: Vec2::new(num(&root, "width"), num(&root, "height")), items: items.collect(), hits: mermaid_hit_regions(source) })
    }

    /// Read once for as long as it is shown.
    fn of(ctx: &egui::Context, source: &str, dark: bool) -> Option<Arc<Picture>> {
        let id = egui::Id::unique(("ai_diagram", source, dark));
        ctx.data(|d| d.get_temp::<Option<Arc<Picture>>>(id)).unwrap_or_else(|| {
            let p = Picture::read(source, dark).map(Arc::new);
            ctx.data_mut(|d| d.insert_temp(id, p.clone()));
            p
        })
    }

    fn paint(&self, ui: &Ui, at: Pos2, k: f32) {
        let p = ui.painter();
        let to = |q: Pos2| at + q.to_vec2() * k;
        for item in &self.items {
            match item {
                Item::Box { rect, radius, fill, stroke } => {
                    p.rect(Rect::from_min_max(to(rect.min), to(rect.max)), radius * k, *fill, Stroke::new(k, *stroke), StrokeKind::Middle);
                }
                Item::Line { ends, width, color, dash } => {
                    let (ends, stroke) = (ends.map(to), Stroke::new(width * k, *color));
                    match dash {
                        Some((on, off)) => p.extend(Shape::dashed_line(&ends, stroke, on * width * k, off * width * k)),
                        None => _ = p.line_segment(ends, stroke),
                    }
                }
                Item::Arrow(points, color) => {
                    p.add(Shape::convex_polygon(points.iter().map(|&q| to(q)).collect(), *color, Stroke::NONE));
                }
                Item::Text { at, px, color, text } => {
                    let g = p.layout_no_wrap(text.clone(), reg(px * k), *color);
                    let base = g.rows.first().and_then(|r| Some(r.pos.y + r.row.glyphs.first()?.pos.y)).unwrap_or(0.0);
                    p.galley(to(*at) - Vec2::new(g.size().x / 2.0, base), g, *color);
                }
            }
        }
    }

    /// What is at `at`, a place in the diagram.
    fn hit(&self, at: Vec2) -> Option<Link> {
        let (x, y) = (at.x as f64, at.y as f64);
        let h = self.hits.iter().find(|h| h.x <= x && x <= h.x + h.w && h.y <= y && y <= h.y + h.h)?;
        Some(if h.kind == "jump" { Link::Jump(h.value.parse().ok()?) } else { Link::Highlight(h.value.clone()) })
    }
}

/// A diagram in the chat; `None` when this is no diagram that can be drawn,
/// else what was clicked: a node, or the diagram to see it larger.
pub(crate) fn show(ui: &mut Ui, source: &str, dark: bool) -> Option<Option<Link>> {
    let p = Picture::of(ui.ctx(), source, dark)?;
    // A wide one is made smaller, as in Python and on the web.
    let k = (ui.available_width() / p.size.x).min(1.0);
    let (r, resp) = ui.allocate_exact_size(p.size * k, Sense::click());
    p.paint(ui, r.min, k);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open larger view");
    Some(resp.clicked().then(|| {
        let at = resp.interact_pointer_pos().unwrap_or_default();
        p.hit((at - r.min) / k).unwrap_or_else(|| Link::Diagram(source.to_string()))
    }))
}

/// The window with a diagram, twice as large at first.
pub(crate) struct Zoom {
    source: String,
    scale: f32,
}

/// Python's largest picture.
const MAX_EDGE: f32 = 4096.0;

impl Zoom {
    pub fn new(source: String) -> Zoom {
        Zoom { source, scale: 2.0 }
    }

    /// Draws it; (still open, what was clicked).
    pub fn window(&mut self, ctx: &egui::Context, tk: &Tokens, base: f32) -> (bool, Option<Link>) {
        let Some(p) = Picture::of(ctx, &self.source, tk.dark) else { return (false, None) };
        let scale = |k: f32| k.min(MAX_EDGE / p.size.x.max(p.size.y));
        let first = (p.size * 2.0).round();
        let size = Vec2::new((first.x + 48.0).clamp(480.0, 960.0), (first.y + 160.0).clamp(360.0, 720.0));
        let w = crate::win::Client { id: egui::Id::unique("ai_diagram"), title: "Diagram", size, min: Vec2::new(200.0, 260.0), modal: true, fill: tk.win_bg };
        let (mut open, mut close, mut link) = (true, false, None);
        crate::win::client(ctx, w, &mut open, |ui, r| {
            let mut r = r.shrink(11.0);
            let mut take = |h: f32, bottom: bool| {
                let (a, b) = if bottom { r.split_top_bottom_at_y(r.bottom() - h) } else { r.split_top_bottom_at_y(r.top() + h) };
                let (part, rest) = if bottom { (b, a.with_max_y(a.bottom() - 6.0)) } else { (a, b.with_min_y(b.top() + 6.0)) };
                r = rest;
                part
            };
            let hint = take(label_h(ui, base), false);
            text_at(ui, hint, "Scroll to zoom. Click a task/core in the figure or a name below.", reg(base), if tk.dark { hex(0x8b98a8) } else { hex(0x555555) });
            let foot = take(28.0, true);
            let b = Rect::from_min_max(Pos2::new(foot.right() - btn_w(ui, base, "Close"), foot.top()), foot.max);
            close = qbtn_at(ui, tk, base, b, "Close", true, ui.scope_id().with("close")).clicked();
            if !mermaid_link_targets(&self.source).is_empty() {
                let r = take(80.0, true);
                let (bg, ink) = if tk.dark { (hex(0x12161d), hex(0xdbe2ea)) } else { (hex(0xF7F9FC), hex(0x1E1E1E)) };
                ui.painter().rect(r.shrink(0.5), 3.0, bg, Stroke::new(1.0, tk.control_border), StrokeKind::Middle);
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(4.0)));
                qt_scroll(&mut inner, |ui, look| {
                    egui::ScrollArea::vertical().id_salt("links").auto_shrink(false).show(ui, |ui| {
                        ui.set_style(look);
                        diagram_links(ui, &self.source, &MdStyle::new(tk.dark, ink, base), &mut link);
                    })
                });
            }
            let view = r;
            if ui.rect_contains_pointer(view) {
                // A step for each turn of the wheel.
                let turns = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).filter(|&y| y != 0.0).collect::<Vec<_>>());
                for y in turns {
                    self.scale = (self.scale * if y > 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(0.5, 6.0);
                }
            }
            let k = scale(self.scale);
            let size = p.size * k;
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(view));
            let bars = egui::containers::scroll_area::ScrollSource { mouse_wheel: false, ..Default::default() };
            qt_scroll(&mut inner, |ui, _| egui::ScrollArea::both().id_salt("figure").auto_shrink(false).scroll_source(bars).show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(size.max(ui.available_size()), Sense::hover());
                let at = Rect::from_center_size(r.center(), size);
                let resp = ui.interact(at, ui.scope_id().with("figure"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                p.paint(ui, at.min, k);
                if resp.clicked() {
                    link = p.hit((resp.interact_pointer_pos().unwrap_or_default() - at.min) / k).or(link.take());
                }
            }));
        });
        (open && !close, link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_shapes_of_a_diagram() {
        let p = Picture::read("sequenceDiagram\nparticipant L as Low[266]\nL-->>H: take\nNote over H: jump:12.5", true).unwrap();
        let count = |f: fn(&Item) -> bool| p.items.iter().filter(|i| f(i)).count();
        assert_eq!(p.size, Vec2::new(302.0, 172.0));
        assert_eq!(count(|i| matches!(i, Item::Box { .. })), 4); // the ground, two heads and the note
        assert_eq!(count(|i| matches!(i, Item::Line { dash: Some((5.0, 3.0)), .. })), 1);
        assert_eq!(count(|i| matches!(i, Item::Line { dash: Some((4.0, 3.0)), .. })), 2);
        assert_eq!(count(|i| matches!(i, Item::Arrow(q, _) if q.len() == 3)), 1);
        assert!(p.items.iter().any(|i| matches!(i, Item::Text { text, at, .. } if text == "Low[266]" && *at == Pos2::new(76.0, 37.0))));
        assert_eq!(p.hit(Vec2::new(80.0, 30.0)), Some(Link::Highlight("Low[266]".into())));
        assert_eq!(p.hit(Vec2::new(80.0, 90.0)), None);
        assert!(Picture::read("pie title x", true).is_none());
        let jump = Picture::read("graph TD\nA[late jump:12.5]", false).unwrap();
        assert_eq!(jump.hit(Vec2::new(70.0, 55.0)), Some(Link::Jump(12.5)));
    }
}
