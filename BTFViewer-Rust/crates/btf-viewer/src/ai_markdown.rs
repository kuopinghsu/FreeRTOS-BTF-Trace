//! AI answers → egui. The core splits an answer by the rules of Python's
//! `markdown_to_safe_html` (`answer_tree`); here it is laid out the way Qt
//! lays out that HTML, with the viewer links `jump:T`, `range:A/B`,
//! `btfhighlight:`, `btfstats:` to click.
use crate::notebook_dialog::{label_h, qt_scroll};
use crate::theme::hex;
use btf_core::ai::report::{answer_tree, Node};
use egui::{Align, Color32, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use regex::Regex;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock as Lazy};

/// A clicked chat link.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Jump(f64),
    Range(f64, f64),
    Highlight(String),
    Stats(String),
    Url(String),
    /// `btfctx:view/N` (request context of entry N).
    Context(usize),
    /// `btffold:open|close/ID` — Evidence disclosure folds.
    Fold { open: bool, id: String },
    /// `btfnext:run|text/N` — generated / prose next-step prompts.
    Next { action: String, index: usize },
    /// `btfexp:save/all`: keep the finding as local knowledge.
    SaveKnowledge,
    /// `btfaction:undo/BATCH`: take back what an answer did to the window.
    Undo(String),
    /// `btfmermaid:zoom/…`: the source of a diagram to show larger.
    Diagram(String),
}

static JUMP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"jump:([0-9]+(?:\.[0-9]+)?)").unwrap());
static JUMP_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfjump:(?://)?(?:time/)?([0-9]+(?:\.[0-9]+)?)").unwrap());
static RANGE_HREF_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)btfrange:(?://)?([0-9]+(?:\.[0-9]+)?)/([0-9]+(?:\.[0-9]+)?)").unwrap());
static HIGHLIGHT_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfhighlight:(?://)?(?:task/)?(.+)$").unwrap());
static STATS_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^btfstats:(?:section/)?([A-Za-z0-9_\-]+)$").unwrap());
static CTX_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfctx:(?://)?view[/:](\d+)").unwrap());
static FOLD_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btffold:(?://)?(open|close)[/:]([^?\s#]+)").unwrap());
static NEXT_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfnext:(?://)?([a-z_]+)/([^?\s#]*)").unwrap());
static EXP_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfexp:(?://)?([a-z_]+)/([^?\s#]*)").unwrap());
static ACTION_HREF_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)btfaction:(?://)?undo[/:]([^?\s#]+)").unwrap());

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let digit = |c: u8| char::from(c).to_digit(16);
            if let (Some(a), Some(c)) = (digit(b[i + 1]), digit(b[i + 2])) {
                out.push((a * 16 + c) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Map an href to a viewer action (`_on_jump_link` scheme dispatch).
pub fn parse_href(href: &str) -> Option<Link> {
    let h = href.trim();
    let low = h.to_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("mailto:") {
        return Some(Link::Url(h.to_string()));
    }
    if low.starts_with("btfrange:") {
        let c = RANGE_HREF_RE.captures(h)?;
        return Some(Link::Range(c[1].parse().ok()?, c[2].parse().ok()?));
    }
    if low.starts_with("btfjump:") {
        let c = JUMP_HREF_RE.captures(h)?;
        return Some(Link::Jump(c[1].parse().ok()?));
    }
    if low.starts_with("btfhighlight:") {
        let c = HIGHLIGHT_HREF_RE.captures(h)?;
        let name = percent_decode(c[1].trim().trim_start_matches('/'));
        return (!name.is_empty()).then_some(Link::Highlight(name));
    }
    if low.starts_with("btfstats:") {
        let sid = match STATS_HREF_RE.captures(h) {
            Some(c) => c[1].trim().to_string(),
            None => {
                let rest = h.split_once(':').map(|x| x.1).unwrap_or("").trim().trim_start_matches('/');
                rest.strip_prefix("section/").unwrap_or(rest).trim().to_string()
            }
        };
        return (!sid.is_empty()).then_some(Link::Stats(sid));
    }
    if low.starts_with("btfctx:") {
        let c = CTX_HREF_RE.captures(h)?;
        return Some(Link::Context(c[1].parse().ok()?));
    }
    if low.starts_with("btffold:") {
        // `parse_btf_fold_href`.
        let c = FOLD_HREF_RE.captures(h)?;
        return Some(Link::Fold { open: c[1].eq_ignore_ascii_case("open"), id: percent_decode(&c[2]) });
    }
    if low.starts_with("btfnext:") {
        // `parse_btf_next_href`; a bad index runs step 0 like Python.
        let c = NEXT_HREF_RE.captures(h)?;
        let key = if c[2].is_empty() { "0" } else { &c[2] };
        return Some(Link::Next { action: c[1].to_lowercase(), index: key.parse().unwrap_or(0) });
    }
    if low.starts_with("btfexp:") {
        // `parse_btf_exp_href`; "save" is the only action there is.
        let c = EXP_HREF_RE.captures(h)?;
        return c[1].eq_ignore_ascii_case("save").then_some(Link::SaveKnowledge);
    }
    if low.starts_with("btfaction:") {
        // `parse_btf_action_href`; actions are applied without asking, so
        // "apply" and "skip" have nothing to do.
        return Some(Link::Undo(ACTION_HREF_RE.captures(h)?[1].to_string()));
    }
    None
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
    /// Where it leads when that is not in `link`.
    to: Option<Link>,
}

#[derive(Debug, PartialEq)]
struct Cell {
    head: bool,
    align: Align,
    spans: Vec<Span>,
}

#[derive(Debug, PartialEq)]
enum Block {
    Para(Vec<Span>),
    Heading { large: bool, spans: Vec<Span> },
    Code(String),
    /// The source of a ```mermaid block.
    Diagram(String),
    Rule,
    /// A line of a list, with its number or a dot; the first or last one.
    Item { number: Option<String>, spans: Vec<Span>, ends: (bool, bool) },
    Quote(Vec<Span>),
    Table(Vec<Vec<Cell>>),
    /// `<details>`; `inner`: it is inside another one.
    Fold { id: String, title: Vec<Span>, open: bool, inner: bool, body: Vec<Block> },
}

impl Block {
    /// The space Qt leaves above and below it.
    fn margins(&self) -> (f32, f32) {
        match self {
            Block::Para(_) | Block::Diagram(_) => (4.0, 4.0),
            Block::Heading { .. } => (8.0, 4.0),
            Block::Code(_) | Block::Quote(_) => (6.0, 6.0),
            Block::Rule | Block::Table(_) => (8.0, 8.0),
            Block::Item { ends, .. } => (if ends.0 { 4.0 } else { 2.0 }, if ends.1 { 4.0 } else { 2.0 }),
            Block::Fold { inner, .. } => (if *inner { 4.0 } else { 6.0 }, 4.0),
        }
    }
}

fn spans(nodes: &[Node], like: &Span, out: &mut Vec<Span>) {
    for n in nodes {
        let mut s = like.clone();
        match n.tag.as_str() {
            "" => {
                s.text = n.text.clone();
                out.push(s);
                continue;
            }
            "br" => {
                s.text = "\n".into();
                out.push(s);
                continue;
            }
            "strong" | "b" => s.bold = true,
            "em" | "i" => s.italic = true,
            "del" | "s" => s.strike = true,
            "code" => s.code = true,
            "a" => s.link = n.attr("href").map(String::from),
            _ => {}
        }
        spans(&n.kids, &s, out);
    }
}

fn spans_of(n: &Node) -> Vec<Span> {
    let mut out = vec![];
    spans(&n.kids, &Span::default(), &mut out);
    out
}

fn rows(nodes: &[Node], out: &mut Vec<Vec<Cell>>) {
    for n in nodes {
        match n.tag.as_str() {
            "tr" => {
                let cells = n.kids.iter().filter(|c| c.tag == "th" || c.tag == "td");
                out.push(cells.map(|c| Cell {
                    head: c.tag == "th",
                    align: match c.attr("align") {
                        Some("right") => Align::Max,
                        Some("center") => Align::Center,
                        _ => Align::Min,
                    },
                    spans: spans_of(c),
                }).collect());
            }
            "" => {}
            _ => rows(&n.kids, out),
        }
    }
}

fn blocks_of(nodes: &[Node], inner: bool) -> Vec<Block> {
    let mut out = vec![];
    for n in nodes {
        match n.tag.as_str() {
            "p" => out.push(Block::Para(spans_of(n))),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => out.push(Block::Heading { large: n.tag <= "h2".to_string(), spans: spans_of(n) }),
            "pre" if n.attr("class") == Some("mermaid") => out.push(Block::Diagram(n.all_text())),
            "pre" => out.push(Block::Code(n.all_text())),
            "blockquote" => out.push(Block::Quote(spans_of(n))),
            "hr" => out.push(Block::Rule),
            "ul" | "ol" => {
                let mut number: u64 = n.attr("start").and_then(|v| v.parse().ok()).unwrap_or(1);
                for (i, item) in n.kids.iter().enumerate() {
                    number = item.attr("value").and_then(|v| v.parse().ok()).unwrap_or(number);
                    let ends = (i == 0, i + 1 == n.kids.len());
                    out.push(Block::Item { number: (n.tag == "ol").then(|| format!("{number}.")), spans: spans_of(item), ends });
                    number += 1;
                }
            }
            "table" => {
                let mut t = vec![];
                rows(&n.kids, &mut t);
                out.push(Block::Table(t));
            }
            "details" => {
                let (title, body) = n.kids.split_first().map_or((vec![], &[][..]), |(t, b)| (spans_of(t), b));
                out.push(Block::Fold { id: n.attr("id").unwrap_or_default().into(), title, open: n.attr("open").is_some(), inner: n.attr("class") == Some("l2"), body: blocks_of(body, true) });
            }
            _ => out.extend(blocks_of(&n.kids, inner)),
        }
    }
    out
}

/// Colours / sizes for one bubble.
#[derive(Clone, Copy)]
pub struct MdStyle {
    pub dark: bool,
    pub fg: Color32,
    pub link: Color32,
    pub quote: Color32,
    pub pre_bg: Color32,
    pub pre_border: Color32,
    pub border: Color32,
    pub size: f32,
    /// A plain `QLabel`: Qt's own margins, not the style sheet of the log.
    pub label: bool,
}

impl MdStyle {
    pub fn new(dark: bool, fg: Color32, size: f32) -> Self {
        if dark {
            MdStyle {
                dark,
                fg,
                link: hex(0x5b9bd5),
                quote: hex(0xa8b4c4),
                pre_bg: hex(0x1a2230),
                pre_border: hex(0x3a4658),
                border: hex(0x3a4658),
                size,
                label: false,
            }
        } else {
            MdStyle {
                dark,
                fg,
                link: hex(0x0066CC),
                quote: hex(0x555555),
                pre_bg: hex(0xFFFFFF),
                pre_border: hex(0xDDDDDD),
                border: hex(0xDDDDDD),
                size,
                label: false,
            }
        }
    }
}

/// `font-size:small` of Qt.
pub(crate) fn small(size: f32) -> f32 {
    (size * 0.8).round()
}

/// Lays `spans` out in lines as high as Qt's.
fn layout(ui: &Ui, spans: &[Span], st: &MdStyle, size: f32, color: Color32, width: f32, align: Align) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob { halign: align, ..Default::default() };
    job.wrap.max_width = width;
    let line = label_h(ui, size);
    for s in spans {
        let family = match (s.code, s.bold) {
            (true, true) => FontFamily::Name(crate::fonts::MONO_BOLD.into()),
            (true, false) => FontFamily::Monospace,
            (false, true) => FontFamily::Name(crate::fonts::BOLD.into()),
            (false, false) => FontFamily::Proportional,
        };
        let ink = if s.link.is_some() || s.to.is_some() { st.link } else { color };
        let on = |yes: bool| if yes { Stroke::new(1.0, ink) } else { Stroke::NONE };
        job.append(&s.text, 0.0, egui::TextFormat {
            font_id: FontId::new(if s.code { small(size) } else { size }, family),
            line_height: Some(line),
            color: ink,
            background: if s.code { Color32::from_rgba_unmultiplied(127, 127, 127, 46) } else { Color32::TRANSPARENT },
            italics: s.italic,
            underline: on(ink == st.link),
            strikethrough: on(s.strike),
            valign: Align::BOTTOM,
            ..Default::default()
        });
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// One text, so that a selection over links and bold words is copied as it
/// reads. `align`: where its lines stand in `r`.
fn put(ui: &mut Ui, r: Rect, galley: Arc<egui::Galley>, spans: &[Span], out: &mut Option<Link>) {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    if !ui.is_rect_visible(r) {
        return;
    }
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let at = match galley.job.halign {
        Align::Min => r.left_top(),
        Align::Center => r.center_top(),
        Align::Max => r.right_top(),
    };
    let link = resp.hover_pos().and_then(|p| {
        let n = char_at(&galley, p - at)?;
        let mut end = 0;
        spans.iter().find(|s| {
            end += s.text.chars().count();
            n < end
        })
    });
    let link = link.filter(|s| s.link.is_some() || s.to.is_some());
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, at, galley, ui.visuals().text_color(), Stroke::NONE);
    if let Some(s) = link {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            *out = s.to.clone().or_else(|| parse_href(s.link.as_deref()?));
        }
    }
}

/// A paragraph over the whole width.
fn inline(ui: &mut Ui, spans: &[Span], st: &MdStyle, size: f32, color: Color32, out: &mut Option<Link>) {
    let g = layout(ui, spans, st, size, color, ui.available_width(), Align::Min);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y), Sense::hover());
    put(ui, r, g, spans, out);
}

/// The character under `at`, a point of its galley.
pub(crate) fn char_at(g: &egui::Galley, at: egui::Vec2) -> Option<usize> {
    let mut n = 0;
    for row in &g.rows {
        if row.rect().y_range().contains(at.y) {
            let x = at.x - row.pos.x;
            let i = row.glyphs.iter().position(|g| (g.pos.x..g.pos.x + g.advance_width).contains(&x))?;
            return Some(n + i);
        }
        n += row.glyphs.len() + usize::from(row.ends_with_newline);
    }
    None
}

fn code(ui: &mut Ui, c: &str, st: &MdStyle) {
    let frame = egui::Frame::new().fill(st.pre_bg).stroke(Stroke::new(1.0, st.pre_border)).corner_radius(4).inner_margin(8);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(egui::RichText::new(c).monospace().size(small(st.size)).color(st.fg)).wrap());
    });
}

/// `_link_row_html(source)`: the times and names of a diagram, to click.
pub(crate) fn diagram_links(ui: &mut Ui, source: &str, st: &MdStyle, out: &mut Option<Link>) {
    let mut row: Vec<Span> = vec![];
    for (kind, value) in btf_core::ai::report::mermaid::mermaid_link_targets(source) {
        if !row.is_empty() {
            row.push(Span { text: " · ".into(), ..Default::default() });
        }
        let link = if kind == "jump" { Link::Jump(value.parse().unwrap_or_default()) } else { Link::Highlight(value.clone()) };
        let text = if kind == "jump" { format!("jump:{value}") } else { value };
        row.push(Span { text, to: Some(link), ..Default::default() });
    }
    if !row.is_empty() {
        inline(ui, &row, st, st.size, st.fg, out);
    }
}

/// Draws `bs`, the space between two the larger one of theirs. Below a
/// table or a fold (a table for Qt), theirs add up.
fn blocks(ui: &mut Ui, bs: &[Block], st: &MdStyle, out: &mut Option<Link>) {
    let mut above: Option<&Block> = None;
    for b in bs {
        if let Some(a) = above.replace(b) {
            let of = |b: &Block| match b {
                Block::Para(_) if st.label => (12.0, 12.0),
                Block::Item { ends, .. } if st.label => (if ends.0 { 12.0 } else { 0.0 }, if ends.1 { 12.0 } else { 0.0 }),
                _ => b.margins(),
            };
            let (below, top) = (of(a).1, of(b).0);
            ui.add_space(if matches!(a, Block::Table(_) | Block::Fold { .. }) { below + top } else { below.max(top) });
        }
        block(ui, b, st, out);
    }
}

fn block(ui: &mut Ui, b: &Block, st: &MdStyle, out: &mut Option<Link>) {
    match b {
        Block::Para(s) => inline(ui, s, st, st.size, st.fg, out),
        Block::Heading { large, spans } => {
            let bold: Vec<Span> = spans.iter().map(|x| Span { bold: true, ..x.clone() }).collect();
            inline(ui, &bold, st, if *large { (st.size * 1.2).round() } else { st.size }, st.fg, out);
        }
        Block::Code(c) => code(ui, c, st),
        Block::Diagram(src) => match crate::ai_diagram::show(ui, src, st.dark) {
            None => code(ui, src, st),
            Some(link) => {
                *out = link.or(out.take());
                ui.add_space(4.0);
                diagram_links(ui, src, st, out);
            }
        },
        Block::Rule => {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), label_h(ui, st.size)), Sense::hover());
            ui.painter().hline(r.x_range(), r.center().y.floor() + 0.5, Stroke::new(1.0, st.border));
        }
        Block::Item { number, spans, .. } => {
            let indent = if st.label { 40.0 } else { 60.0 };
            let g = layout(ui, spans, st, st.size, st.fg, (ui.available_width() - indent).max(20.0), Align::Min);
            let line = label_h(ui, st.size);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y.max(line)), Sense::hover());
            let text = r.with_min_x(r.left() + indent);
            match number {
                None => {
                    let r = (line / 3.0).floor() / 2.0;
                    let space = ui.painter().layout_no_wrap(" ".into(), FontId::proportional(st.size), st.fg).size().x.round();
                    ui.painter().circle_filled(text.left_top() + Vec2::new(-space - r, line / 2.0), r, st.fg);
                }
                Some(n) => {
                    let n = ui.painter().layout_no_wrap(n.clone(), FontId::proportional(st.size), st.fg);
                    let at = Rect::from_min_size(text.left_top(), Vec2::new(0.0, line)).left_center() - Vec2::new(n.size().x + 3.0, n.size().y / 2.0);
                    ui.painter().galley(at, n, st.fg);
                }
            }
            put(ui, text, g, spans, out);
        }
        Block::Quote(s) => {
            let frame = egui::Frame::new().inner_margin(egui::Margin { left: 13, right: 10, top: 4, bottom: 4 });
            let r = frame.show(ui, |ui| inline(ui, s, st, st.size, st.quote, out)).response.rect;
            ui.painter().rect_filled(r.with_max_x(r.left() + 3.0), 0.0, st.link);
        }
        Block::Table(rows) => table(ui, rows, st, out),
        Block::Fold { id, title, open, inner, body } => {
            let (border, bg, ink) = match (st.dark, *inner) {
                (true, false) => (0x3a4658, 0x1a2230, 0xc5d0dc),
                (true, true) => (0x2f3848, 0x161c28, 0xa8b4c4),
                (false, false) => (0xc5ced9, 0xffffff, 0x333333),
                (false, true) => (0xd9e0ea, 0xf4f6f9, 0x555555),
            };
            egui::Frame::new()
                .fill(hex(bg))
                .stroke(Stroke::new(1.0, hex(border)))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .outer_margin(egui::Margin { left: if *inner { 10 } else { 0 }, ..Default::default() })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let size = if *inner { small(st.size) } else { st.size };
                    let head: String = title.iter().map(|s| s.text.as_str()).collect();
                    let head = egui::RichText::new(format!("{} {head}", if *open { "▾" } else { "▸" })).family(FontFamily::Name(crate::fonts::SEMIBOLD.into()));
                    if fold_title(ui, head.size(size).color(hex(ink)), size) {
                        *out = Some(Link::Fold { open: !open, id: id.clone() });
                    }
                    if *open && !body.is_empty() {
                        ui.add_space(body[0].margins().0.max(2.0));
                        blocks(ui, body, st, out);
                    }
                });
        }
    }
}

/// The title of a fold, to click.
pub(crate) fn fold_title(ui: &mut Ui, text: egui::RichText, size: f32) -> bool {
    let text = text.line_height(Some(label_h(ui, size)));
    ui.add(egui::Label::new(text).wrap().selectable(false).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The widths Qt gives the columns of a table `total` wide, from the least
/// and the best width of each.
fn column_widths(least: &[f32], best: &[f32], total: f32) -> Vec<f32> {
    let mut w = least.to_vec();
    loop {
        let left = total - w.iter().sum::<f32>();
        let short: Vec<usize> = (0..w.len()).filter(|&i| w[i] + 0.5 < best[i]).collect();
        if left < 0.5 || w.is_empty() {
            return w;
        }
        if short.is_empty() {
            // All have what they need: the rest is shared out.
            let each = left / w.len() as f32;
            return w.iter().map(|x| x + each).collect();
        }
        let each = left / short.len() as f32;
        for i in short {
            w[i] = (w[i] + each).min(best[i]);
        }
    }
}

fn table(ui: &mut Ui, rows: &[Vec<Cell>], st: &MdStyle, out: &mut Option<Link>) {
    // The border and the padding on each side of a cell.
    const SIDE: Vec2 = Vec2::new(9.0, 5.0);
    let (head_bg, head_ink, bg, ink) = if st.dark { (0x243044, 0xe8eef6, 0x1a2230, 0xdbe2ea) } else { (0xE8EEF4, 0x1E1E1E, 0xFFFFFF, 0x1E1E1E) };
    let text = |c: &Cell| -> Vec<Span> { c.spans.iter().map(|s| Span { bold: s.bold || c.head, ..s.clone() }).collect() };
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    let (mut least, mut best) = (vec![2.0 * SIDE.x; n], vec![2.0 * SIDE.x; n]);
    for row in rows {
        for (i, c) in row.iter().enumerate() {
            let s = text(c);
            let whole = layout(ui, &s, st, st.size, st.fg, f32::INFINITY, Align::Min).size().x.ceil();
            // As narrow as its longest word.
            let word = layout(ui, &s, st, st.size, st.fg, 1.0, Align::Min).job.text.split_whitespace()
                .map(|w| ui.painter().layout_no_wrap(w.into(), FontId::proportional(st.size), hex(ink)).size().x.ceil())
                .fold(0.0, f32::max);
            best[i] = best[i].max(whole + 2.0 * SIDE.x);
            least[i] = least[i].max(word.min(whole) + 2.0 * SIDE.x);
        }
    }
    let widths = column_widths(&least, &best, ui.available_width());
    let id = ui.next_auto_id();
    qt_scroll(ui, |ui, look| egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        ui.set_style(look);
        for row in rows {
            let cells: Vec<_> = row.iter().zip(&widths).map(|(c, w)| {
                let s = text(c);
                let g = layout(ui, &s, st, st.size, hex(if c.head { head_ink } else { ink }), w - 2.0 * SIDE.x, c.align);
                (c, s, g)
            }).collect();
            let line = label_h(ui, st.size);
            let h = cells.iter().map(|c| c.2.size().y).fold(line, f32::max) + 2.0 * SIDE.y;
            let (r, _) = ui.allocate_exact_size(Vec2::new(widths.iter().sum(), h), Sense::hover());
            let mut x = r.left();
            for ((c, s, g), w) in cells.into_iter().zip(&widths) {
                let cell = Rect::from_min_size(egui::pos2(x, r.top()), Vec2::new(*w, h));
                ui.painter().rect(cell, 0.0, hex(if c.head { head_bg } else { bg }), Stroke::new(1.0, st.border), StrokeKind::Inside);
                x += w;
                let mut inner = cell.shrink2(SIDE);
                // Lower ones stand in the middle.
                inner.min.y += ((inner.height() - g.size().y) / 2.0).max(0.0);
                put(ui, inner, g, &s, out);
            }
        }
    }));
}

/// Open / closed Evidence fold ids (`_open_ev_folds` / `_closed_ev_folds`).
#[derive(Clone, Copy)]
pub struct Folds<'a> {
    pub opened: &'a HashSet<String>,
    pub closed: &'a HashSet<String>,
}

impl std::hash::Hash for Folds<'_> {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        for set in [self.opened, self.closed] {
            let mut ids: Vec<&String> = set.iter().collect();
            ids.sort();
            ids.hash(h);
        }
    }
}

/// Splits an answer once for as long as it is shown.
#[derive(Default)]
struct Reader;

impl egui::cache::ComputerMut<(&str, Folds<'_>), Arc<Vec<Block>>> for Reader {
    fn compute(&mut self, (text, folds): (&str, Folds<'_>)) -> Arc<Vec<Block>> {
        Arc::new(blocks_of(&answer_tree(text, folds.opened, folds.closed), false))
    }
}

/// Render *text* as Markdown with `<details>` Evidence folds in the given
/// open / closed state; returns the clicked link, if any.
pub fn show_folded(ui: &mut Ui, text: &str, st: &MdStyle, folds: &Folds) -> Option<Link> {
    let bs = ui.memory_mut(|m| m.caches.cache::<egui::cache::FrameCache<Arc<Vec<Block>>, Reader>>().get((text, *folds)).clone());
    let mut out = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        blocks(ui, &bs, st, &mut out);
    });
    out
}

/// Plain text with `jump:T` linkified (user bubbles: `_ai_message_body_html`).
pub fn show_plain(ui: &mut Ui, text: &str, st: &MdStyle) -> Option<Link> {
    let mut out = None;
    let span = Span { text: text.to_string(), ..Default::default() };
    // Only jump: tokens are linked in user text.
    let mut pieces = vec![];
    let mut last = 0;
    for c in JUMP_RE.captures_iter(&span.text) {
        let m = c.get(0).unwrap();
        if m.start() > last {
            pieces.push(Span { text: span.text[last..m.start()].to_string(), ..Default::default() });
        }
        pieces.push(Span { text: m.as_str().into(), link: Some(format!("btfjump:time/{}", &c[1])), ..Default::default() });
        last = m.end();
    }
    if last < span.text.len() {
        pieces.push(Span { text: span.text[last..].to_string(), ..Default::default() });
    }
    inline(ui, &pieces, st, st.size, st.fg, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hrefs() {
        assert_eq!(parse_href("btfjump:time/123"), Some(Link::Jump(123.0)));
        assert_eq!(parse_href("btfjump:45.5"), Some(Link::Jump(45.5)));
        assert_eq!(parse_href("btffold:open/ev-subfolds-all"), Some(Link::Fold { open: true, id: "ev-subfolds-all".into() }));
        assert_eq!(parse_href("btffold://close:abc%20d"), Some(Link::Fold { open: false, id: "abc d".into() }));
        assert_eq!(parse_href("btfexp:save/all"), Some(Link::SaveKnowledge));
        assert_eq!(parse_href("btfexp:other/all"), None);
        assert_eq!(parse_href("btfnext:run/2"), Some(Link::Next { action: "run".into(), index: 2 }));
        assert_eq!(parse_href("BTFNEXT:text/"), Some(Link::Next { action: "text".into(), index: 0 }));
        assert_eq!(parse_href("btfnext:run/x"), Some(Link::Next { action: "run".into(), index: 0 }));
        assert_eq!(parse_href("btfrange:1/9"), Some(Link::Range(1.0, 9.0)));
        assert_eq!(parse_href("btfhighlight:task/Task%5B1%5D"), Some(Link::Highlight("Task[1]".into())));
        assert_eq!(parse_href("btfhighlight:%aé%5B%"), Some(Link::Highlight("%aé[%".into())));
        assert_eq!(parse_href("btfstats:section/latency"), Some(Link::Stats("latency".into())));
        assert_eq!(parse_href("btfctx:view/3"), Some(Link::Context(3)));
        assert_eq!(parse_href("btfaction:undo/b2"), Some(Link::Undo("b2".into())));
        assert_eq!(parse_href("btfaction:apply/b2"), None);
    }

    /// What an answer is made of, a line each.
    fn outline(bs: &[Block]) -> Vec<String> {
        let text = |s: &[Span]| -> String { s.iter().map(|s| s.text.as_str()).collect() };
        bs.iter()
            .flat_map(|b| match b {
                Block::Para(s) => vec![text(s)],
                Block::Heading { large, spans } => vec![format!("{} {}", if *large { "H" } else { "h" }, text(spans))],
                Block::Code(s) => vec![format!("code {s}")],
                Block::Diagram(s) => vec![format!("diagram {s}")],
                Block::Rule => vec!["---".into()],
                Block::Item { number, spans, .. } => vec![format!("{} {}", number.as_deref().unwrap_or("*"), text(spans))],
                Block::Quote(s) => vec![format!("> {}", text(s))],
                Block::Table(rows) => rows.iter().map(|r| r.iter().map(|c| format!("|{}{:?} {}", if c.head { "^" } else { "" }, c.align, text(&c.spans))).collect()).collect(),
                Block::Fold { title, open, inner, body, .. } => {
                    let mut v = vec![format!("{} {}{}", if *open { "v" } else { ">" }, text(title), if *inner { " (inner)" } else { "" })];
                    v.extend(outline(body).iter().map(|l| format!("  {l}")));
                    v
                }
            })
            .collect()
    }

    fn read(md: &str) -> Vec<Block> {
        blocks_of(&answer_tree(md, &HashSet::new(), &HashSet::new()), false)
    }

    #[test]
    fn diagrams() {
        let md = "One\n```mermaid\ngraph TD\nA --> B\n```\nsequenceDiagram\nA->>B: x\n- a list\n\nGraph shows the load.\n\n```\ngraph TD\n```";
        assert_eq!(outline(&read(md)), ["One", "diagram graph TD\nA --> B", "diagram sequenceDiagram\nA->>B: x", "* a list", "Graph shows the load.", "code graph TD"]);
    }

    /// Each line is one of its own, as in Python: text after a list is not
    /// part of its last entry.
    #[test]
    fn lines_and_lists() {
        let md = "# A\nx `c` **b**\ny jump:5\n- one\n  - two\nText\n3. c\n4. d\n> q\n> r\n### B\n---\n| a | b |\n|:-:|--:|\n| 1 | **2** |\nEnd";
        assert_eq!(outline(&read(md)), ["H A", "x c b\ny jump:5", "* one", "* two", "Text", "3. c", "4. d", "> q r", "h B", "---", "|^Center a|^Max b", "|Center 1|Max 2", "End"]);
        let Block::Para(s) = &read("a `c` **b** *i* jump:5 `range:1/2`")[0] else { panic!() };
        assert!(s.iter().any(|s| s.code && s.text == "c") && s.iter().any(|s| s.bold && s.text == "b") && s.iter().any(|s| s.italic && s.text == "i"));
        assert_eq!(s.iter().filter_map(|s| s.link.as_deref()).collect::<Vec<_>>(), ["btfjump:time/5", "btfrange:1/2"]);
    }

    #[test]
    fn details_folds() {
        let md = "**Verdict:** x\n\n<details class=\"ai-ev-fold ai-ev-fold-l1\" open>\n<summary>Investigation details</summary>\n\nbody\n<details class=\"ai-ev-fold ai-ev-fold-l2\">\n<summary>Inner</summary>\n- a\n</details>\n\n</details>\n\n```\n<details>\n```";
        let bs = read(md);
        assert_eq!(outline(&bs), ["Verdict: x", "v Investigation details", "  body", "  > Inner (inner)", "code <details>"]);
        let Block::Fold { id, body, .. } = &bs[1] else { panic!() };
        assert_eq!(&btf_core::ai::evidence::evidence_panel_inner_fold_ids(md)[0], id);
        // Opened and closed by the user.
        let Block::Fold { id: within, .. } = &body[1] else { panic!() };
        let set = |s: &str| HashSet::from([s.to_string()]);
        let with = |o: &HashSet<String>, c: &HashSet<String>| outline(&blocks_of(&answer_tree(md, o, c), false));
        assert_eq!(with(&set(within), &HashSet::new())[3..5], ["  v Inner (inner)", "    * a"]);
        assert_eq!(with(&HashSet::new(), &set(id))[1..], ["> Investigation details", "code <details>"]);
    }

    /// As measured in Python: 52, 41 and 157 wanted of 357.
    #[test]
    fn table_columns() {
        let w = |l: &[f32], b: &[f32], t| column_widths(l, b, t).iter().map(|x| x.round()).collect::<Vec<_>>();
        assert_eq!(w(&[52.0, 41.0, 80.0], &[52.0, 41.0, 157.0], 357.0), [88.0, 77.0, 193.0]);
        assert_eq!(w(&[20.0, 40.0], &[30.0, 400.0], 200.0), [30.0, 170.0]);
        assert_eq!(w(&[120.0, 140.0], &[130.0, 400.0], 200.0), [120.0, 140.0]);
    }
}
