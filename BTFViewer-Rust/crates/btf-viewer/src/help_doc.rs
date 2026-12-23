//! The page of the Statistics Reference: what `scripts/build_docs_html.py`
//! writes into `btf_viewer.hlp` (Python shows it in a web view), read into
//! blocks and laid out like its style sheet says.

use egui::{Color32, Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::theme::hex;

// ------------------------------------------------------------------- reading

/// A piece of text in one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub href: Option<String>,
}

pub type Rich = Vec<Span>;

#[derive(Debug)]
pub struct Cell {
    pub text: Rich,
    pub head: bool,
    pub right: bool,
}

/// A formula: MathJax sizes, in ex.
#[derive(Debug)]
pub struct Formula {
    pub svg: String,
    w: f32,
    h: f32,
    below: f32,
}

/// The text in a flowchart.
#[derive(Debug, PartialEq)]
pub struct Label {
    /// In the chart, from its top left corner.
    pub rect: Rect,
    pub text: String,
    /// On a line, which it covers.
    pub edge: bool,
}

/// A flowchart in one theme.
#[derive(Debug)]
pub struct Chart {
    /// Without the labels: they are HTML inside the SVG.
    pub svg: String,
    pub size: Vec2,
    pub labels: Vec<Label>,
    pub color: Color32,
}

#[derive(Debug)]
pub enum Block {
    /// An empty paragraph to scroll to.
    Anchor(String),
    Heading { level: u8, id: Option<String>, text: Rich },
    Text(Rich),
    List { ordered: bool, items: Vec<Rich> },
    Table(Vec<Vec<Cell>>),
    Code(String),
    Formula(Formula),
    /// Dark, light.
    Chart(Vec<Chart>),
}

#[derive(Debug, Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
    /// The sub-headings of each section: (id, title).
    pub subs: HashMap<String, Vec<(String, String)>>,
}

macro_rules! re {
    ($s:expr) => {{
        static R: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new($s).expect("a valid pattern"));
        &*R
    }};
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[at..].split('"').next()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&#39;", "'").replace("&nbsp;", "\u{a0}").replace("&amp;", "&")
}

/// The end of the element that starts `s`, elements of its kind inside it included.
fn element_end(s: &str, name: &str) -> usize {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let (mut depth, mut at) = (0, 0);
    loop {
        let Some(c) = s[at..].find(&close) else { return s.len() };
        let o = s[at..].find(&open).unwrap_or(usize::MAX);
        if o < c {
            depth += 1;
            at += o + open.len();
        } else {
            depth -= 1;
            at += c + close.len();
            if depth <= 0 {
                return at;
            }
        }
    }
}

#[derive(Default)]
struct Reader {
    doc: Doc,
    text: Rich,
    /// Of the heading being read.
    id: Option<String>,
    bold: u32,
    italic: u32,
    code: u32,
    href: Option<String>,
    pre: bool,
    items: Vec<Rich>,
    rows: Vec<Vec<Cell>>,
}

impl Reader {
    fn push(&mut self, s: &str) {
        let s = unescape(s);
        let mut out = String::new();
        if self.pre {
            out = s;
        } else {
            // White space is one space, and none at the start.
            let mut gap = self.text.last().is_none_or(|l| l.text.ends_with(' '));
            for c in s.chars() {
                let space = matches!(c, ' ' | '\n' | '\t' | '\r');
                if !(space && gap) {
                    out.push(if space { ' ' } else { c });
                }
                gap = space;
            }
        }
        if out.is_empty() {
            return;
        }
        let new = Span { text: out, bold: self.bold > 0, italic: self.italic > 0, code: self.code > 0, href: self.href.clone() };
        match self.text.last_mut() {
            Some(l) if (l.bold, l.italic, l.code, &l.href) == (new.bold, new.italic, new.code, &new.href) => l.text += &new.text,
            _ => self.text.push(new),
        }
    }

    fn take(&mut self) -> Rich {
        let mut t = std::mem::take(&mut self.text);
        while let Some(l) = t.last_mut() {
            l.text.truncate(l.text.trim_end_matches(' ').len());
            if !l.text.is_empty() {
                break;
            }
            t.pop();
        }
        t
    }

    fn tag(&mut self, name: &str, tag: &str, end: bool) {
        let by = |n: &mut u32| *n = if end { n.saturating_sub(1) } else { *n + 1 };
        match name {
            "strong" | "b" => by(&mut self.bold),
            "em" | "i" => by(&mut self.italic),
            "code" => by(&mut self.code),
            "a" => {
                self.href = attr(tag, "href").filter(|_| !end).map(unescape);
                if let Some(id) = attr(tag, "id") {
                    self.doc.blocks.push(Block::Anchor(id.into()));
                }
            }
            "br" => self.push(" "),
            "h1" | "h2" | "h3" | "h4" | "h5" => {
                let text = self.take();
                if !end {
                    self.id = attr(tag, "id").map(String::from);
                } else if !text.is_empty() {
                    self.doc.blocks.push(Block::Heading { level: name.as_bytes()[1] - b'0', id: self.id.take(), text });
                }
            }
            "p" => {
                let text = self.take();
                if !text.is_empty() {
                    self.doc.blocks.push(Block::Text(text));
                }
            }
            "li" => {
                let text = self.take();
                if end {
                    self.items.push(text);
                }
            }
            "ul" | "ol" if end => {
                let items = std::mem::take(&mut self.items);
                self.doc.blocks.push(Block::List { ordered: name == "ol", items });
            }
            "tr" if !end => self.rows.push(vec![]),
            "td" | "th" => {
                let text = self.take();
                match self.rows.last_mut() {
                    Some(r) if !end => r.push(Cell { text, head: name == "th", right: attr(tag, "style").is_some_and(|s| s.contains("right")) }),
                    Some(r) => {
                        if let Some(c) = r.last_mut() {
                            c.text = text;
                        }
                    }
                    None => {}
                }
            }
            "table" if end => {
                let rows = std::mem::take(&mut self.rows);
                self.doc.blocks.push(Block::Table(rows));
            }
            "pre" => {
                let text = self.take();
                self.pre = !end;
                if end {
                    let text: String = text.into_iter().map(|s| s.text).collect();
                    self.doc.blocks.push(Block::Code(text.trim_end_matches('\n').into()));
                }
            }
            _ => {}
        }
    }
}

pub fn read(html: &str) -> Doc {
    let mut r = Reader::default();
    if let Some(m) = re!(r#"(?s)<script type="application/json" id="statistics-subsections">(.*?)</script>"#).captures(html) {
        let subs: HashMap<String, Vec<HashMap<String, String>>> = serde_json::from_str(&m[1]).unwrap_or_default();
        let pair = |s: &HashMap<String, String>| Some((s.get("id")?.clone(), s.get("title")?.clone()));
        r.doc.subs = subs.into_iter().map(|(k, v)| (k, v.iter().filter_map(pair).collect())).collect();
    }
    let start = html.find("<body").unwrap_or(0);
    let mut s = &html[start..html.rfind("</body>").unwrap_or(html.len())];
    // The letters of all formulas come first.
    let mut letters: HashMap<&str, &str> = HashMap::new();
    let mut in_chart = false;
    while let Some(lt) = s.find('<') {
        r.push(&s[..lt]);
        s = &s[lt..];
        let gt = s.find('>').map_or(s.len(), |g| g + 1);
        let tag = &s[..gt];
        let end = tag.starts_with("</");
        let name = tag.trim_start_matches(['<', '/']).split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        let mut len = gt;
        match name {
            "script" | "style" => len = element_end(s, name),
            "svg" => {
                len = element_end(s, "svg");
                let svg = &s[..len];
                if svg.contains("mjx") || svg.contains("data-mml-node") {
                    r.doc.blocks.extend(formula(svg, &letters).map(Block::Formula));
                } else if in_chart {
                    let chart = chart(svg);
                    match r.doc.blocks.last_mut() {
                        Some(Block::Chart(c)) if c.len() == 1 => c.extend(chart),
                        _ => r.doc.blocks.extend(chart.map(|c| Block::Chart(vec![c]))),
                    }
                } else {
                    letters.extend(re!(r#"<path id="([^"]+)" d="([^"]*)""#).captures_iter(svg).map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str())));
                }
            }
            "div" => in_chart = !end && tag.contains("mermaid"),
            _ => r.tag(name, tag, end),
        }
        s = &s[len..];
    }
    r.doc
}

/// A MathJax formula as a picture of its own, in white.
fn formula(svg: &str, letters: &HashMap<&str, &str>) -> Option<Formula> {
    let ex = |s: &str| s.trim_end_matches("ex").parse::<f32>().ok();
    let below = re!(r"vertical-align: *(-?[0-9.]+)ex").captures(svg).and_then(|m| m[1].parse::<f32>().ok()).unwrap_or(0.0);
    let used: std::collections::BTreeSet<&str> = re!(r##"xlink:href="#([^"]+)""##).captures_iter(svg).map(|m| m.get(1).unwrap().as_str()).collect();
    let defs: String = used.iter().filter_map(|id| Some(format!(r#"<path id="{id}" d="{}"/>"#, letters.get(id)?))).collect();
    let at = svg.find('>')? + 1;
    let (w, h) = (ex(attr(svg, "width")?)?, ex(attr(svg, "height")?)?);
    // `mjx-container use[data-c] { stroke-width: 3 }`
    let svg = format!("{}<defs>{defs}</defs>{}", &svg[..at], &svg[at..]).replace(r#"stroke-width="0""#, r#"stroke-width="3""#).replace("currentColor", "#fff");
    let svg = svg.replacen(attr(&svg, "width")?, &w.to_string(), 1).replacen(attr(&svg, "height")?, &h.to_string(), 1);
    Some(Formula { svg, w, h, below: -below })
}

/// A flowchart, its labels apart.
fn chart(svg: &str) -> Option<Chart> {
    use resvg::usvg::roxmltree::{Document, Node};
    let tree = Document::parse(svg).ok()?;
    let root = tree.root_element();
    let view: Vec<f32> = root.attribute("viewBox")?.split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let [x0, y0, w, h] = view[..] else { return None };
    let shift = |n: Node| -> Vec2 {
        let t = n.attribute("transform").and_then(|t| re!(r"^translate\(([-0-9.]+)[ ,]+([-0-9.]+)\)").captures(t));
        t.and_then(|t| Some(Vec2::new(t[1].parse().ok()?, t[2].parse().ok()?))).unwrap_or_default()
    };
    let mut labels = vec![];
    for n in tree.descendants().filter(|n| n.tag_name().name() == "foreignObject") {
        let num = |a: &str| n.attribute(a).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let text: String = n.descendants().filter(|c| c.is_text()).filter_map(|c| c.text()).collect();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            let at = n.ancestors().map(shift).fold(Vec2::new(num("x") - x0, num("y") - y0), |a, b| a + b);
            let edge = n.ancestors().any(|a| a.attribute("class") == Some("edgeLabels"));
            labels.push(Label { rect: Rect::from_min_size(at.to_pos2(), Vec2::new(num("width"), num("height"))), text, edge });
        }
    }
    let color = re!(r"\.label\{[^}]*;color:#([0-9a-fA-F]{3,6})").captures(svg).map_or("ccc".into(), |m| m[1].to_string());
    let color = if color.len() == 3 { color.chars().flat_map(|c| [c, c]).collect() } else { color };
    let body = re!(r"(?s)<foreignObject.*?</foreignObject>").replace_all(svg, "");
    let svg = body.replacen(r#"width="100%""#, &format!(r#"width="{w}" height="{h}""#), 1);
    Some(Chart { svg, size: Vec2::new(w, h), labels, color: hex(u32::from_str_radix(&color, 16).unwrap_or(0xCCCCCC)) })
}

// -------------------------------------------------------------- laying it out

/// The colours of its style sheet.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub bg: Color32,
    panel: Color32,
    border: Color32,
    fg: Color32,
    para: Color32,
    accent: Color32,
    heads: [Color32; 5],
    code_bg: Color32,
}

pub fn colors(dark: bool) -> Colors {
    let tk = crate::theme::tokens(dark);
    let head = |rgb: u32| crate::theme::readable_on(tk.win_base, hex(rgb), 4.5);
    let heads = if dark { [0x7FA9FF, 0xC4A5F5, 0x5ED9C9, 0xF79BC4, 0xF0A97A] } else { [0x1D4ED8, 0x7C3AED, 0x0F766E, 0xDB2777, 0xC2410C] };
    Colors {
        bg: tk.win_base,
        panel: tk.view_alt,
        border: tk.sep,
        fg: tk.fg,
        para: tk.fg,
        accent: crate::theme::readable_on(tk.win_base, tk.accent_ui, 4.5),
        heads: heads.map(head),
        code_bg: tk.view_alt,
    }
}

/// Size, line height, weight and colour of a text.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    px: f32,
    pub line: f32,
    /// How many times the usual size.
    k: f32,
    bold: bool,
    color: Color32,
    /// The page is in Traditional Chinese.
    tc: bool,
}

pub enum Item {
    Fill { rect: Rect, color: Color32, radius: f32 },
    /// The bullet of a list.
    Dot { at: Pos2, color: Color32 },
    Text { rect: Rect, text: Rich, face: Face, wrap: f32 },
    /// A formula: the block it is in.
    Formula { rect: Rect, block: usize, color: Color32 },
    Chart { rect: Rect, block: usize },
}

impl Item {
    pub fn rect(&self) -> Rect {
        match self {
            Item::Fill { rect, .. } | Item::Text { rect, .. } | Item::Formula { rect, .. } | Item::Chart { rect, .. } => *rect,
            Item::Dot { at, .. } => Rect::from_center_size(*at, Vec2::splat(6.0)),
        }
    }
}

#[derive(Default)]
pub struct Layout {
    pub height: f32,
    pub items: Vec<Item>,
    /// Where the page scrolls to for an id.
    pub anchors: HashMap<String, f32>,
}

const BODY: f32 = 13.5;
const LINE: f32 = 1.65;
const PAD: f32 = 34.0;
/// 1ex of the page's text.
const EX: f32 = 7.09375;

/// (ascent, height) of a font.
fn metrics(ctx: &egui::Context, f: egui::FontId) -> (f32, f32) {
    let g = ctx.fonts_mut(|x| x.layout_no_wrap("H".into(), f, Color32::WHITE));
    g.rows.first().and_then(|r| r.row.glyphs.first()).map_or((0.0, 0.0), |g| (g.font_ascent, g.font_height))
}

/// `text` for egui; `hot` = the span the pointer is on, if that is a link.
pub fn job(ctx: &egui::Context, text: &Rich, face: &Face, c: &Colors, wrap: f32, hot: Option<usize>) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let main = crate::fonts::page(face.px, face.bold, face.tc);
    let (asc, h) = metrics(ctx, main.clone());
    let baseline = asc + 0.5 * (face.line - h);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    for (i, s) in text.iter().enumerate() {
        let link = s.href.is_some();
        let color = if link { c.accent } else { face.color };
        let bold = face.bold || s.bold;
        let mut f = TextFormat { color, italics: s.italic, line_height: Some(face.line), valign: egui::Align::TOP, ..Default::default() };
        if s.code {
            f.font_id = if bold { crate::fonts::mono_bold(12.0 * face.k) } else { egui::FontId::monospace(12.0 * face.k) };
            f.background = c.code_bg;
            f.background_margin = egui::Margin::symmetric(5, 1);
            f.expand_bg = 0.0;
            f.background_corner_radius = 4.into();
        } else {
            f.font_id = crate::fonts::page(face.px, bold, face.tc);
            (f.extra_letter_spacing, f.coords) = crate::fonts::page_cut(face.px);
        }
        if s.code || bold != face.bold {
            // On the same baseline as the rest of the line, without making
            // the line taller: hung from its top, or stood on its bottom.
            let (a, h) = metrics(ctx, f.font_id.clone());
            let hung = 2.0 * (baseline - a) + h;
            (f.line_height, f.valign) = if hung <= face.line { (Some(hung), egui::Align::TOP) } else { (Some(2.0 * face.line - hung), egui::Align::BOTTOM) };
        }
        if link && hot == Some(i) {
            f.underline = egui::Stroke::new(1.0, color);
        }
        // Chinese characters are not of the font with that letter spacing.
        let (mut from, spacing) = (0, f.extra_letter_spacing);
        let mut wide_before = None;
        for (at, ch) in s.text.char_indices().chain([(s.text.len(), '\0')]) {
            let now = is_wide(ch);
            if at == s.text.len() || wide_before.is_some_and(|w| w != now) {
                f.extra_letter_spacing = if wide_before == Some(true) { 0.0 } else { spacing };
                job.append(&s.text[from..at], 0.0, f.clone());
                from = at;
            }
            wide_before = Some(now);
        }
    }
    job
}

/// Never make the job inside `fonts_mut`: [`job`] measures fonts itself, and
/// egui would wait for its own lock.
///
/// The lines are where a web page has them: `line` apart, one with a word of
/// code in it a little more.
pub fn galley(ctx: &egui::Context, job: egui::text::LayoutJob, line: f32) -> std::sync::Arc<egui::Galley> {
    let mut g = broken(ctx, job);
    // Which bytes of the text are code; none in a block of it.
    let code: Vec<_> = g.job.sections.iter().filter(|s| s.format.background != Color32::TRANSPARENT).map(|s| s.byte_range.start.0..s.byte_range.end.0).collect();
    let block = g.job.text.contains('\n');
    let mut chars = g.job.text.char_indices();
    let has_code: Vec<bool> = g
        .rows
        .iter()
        .map(|r| {
            let n = r.row.glyphs.len() + r.ends_with_newline as usize;
            let own: Vec<usize> = chars.by_ref().take(n).map(|(at, _)| at).collect();
            !block && own.iter().any(|at| code.iter().any(|c| c.contains(at)))
        })
        .collect();
    let mut y = 0.0;
    let at: Vec<f32> = has_code.iter().map(|c| { let top = y + if !*c { 0.0 } else if line > 21.0 { 0.5 } else { 0.17 }; y = top + line; top }).collect();
    let px = |y: f32| (y * g.pixels_per_point).round() / g.pixels_per_point;
    let at: Vec<f32> = at.into_iter().map(px).collect();
    let m = std::sync::Arc::make_mut(&mut g);
    for (row, y) in m.rows.iter_mut().zip(at) {
        row.pos.y = y;
    }
    m.rect.max.y = m.rect.min.y + y;
    m.mesh_bounds.max.y = m.mesh_bounds.max.y.max(m.rect.max.y);
    g
}

/// `job` with its lines broken where a browser would: egui would not after a
/// Chinese comma, but in the middle of a name with underscores.
fn broken(ctx: &egui::Context, job: egui::text::LayoutJob) -> std::sync::Arc<egui::Galley> {
    use egui::text::LayoutJob;
    let lay = |job: LayoutJob| ctx.fonts_mut(|f| f.layout_job(job));
    let wrap = job.wrap.max_width;
    if !wrap.is_finite() || job.text.contains('\n') {
        return lay(job);
    }
    let whole = LayoutJob { wrap: egui::text::TextWrapping::no_max_width(), ..job.clone() };
    let one = lay(whole.clone());
    if one.rows.len() != 1 || one.size().x <= wrap {
        return one;
    }
    let letters = letters(&one);
    let (mut breaks, mut start, mut good) = (vec![], 0, 0);
    for (i, &(ch, _, end)) in letters.iter().enumerate() {
        if i > start && may_break(i.checked_sub(2).map(|k| letters[k].0), letters[i - 1].0, ch) {
            good = i;
        }
        // A space at the end of a line hangs over.
        if ch != ' ' && end - letters[start].1 > wrap && i > start {
            start = if good > start { good } else { i };
            breaks.push(start);
        }
    }
    let at: Vec<usize> = job.text.char_indices().map(|c| c.0).collect();
    let mut split = LayoutJob { text: String::new(), sections: vec![], ..whole };
    for s in &job.sections {
        let own = s.byte_range.start.0..s.byte_range.end.0;
        let (mut from, end) = (own.start, own.end);
        let mut text = String::new();
        // One before the first letter belongs to the part before.
        for b in breaks.iter().map(|b| at[*b]).filter(|b| own.start < *b && *b <= own.end) {
            text += &job.text[from..b];
            text.push('\n');
            from = b;
        }
        text += &job.text[from..end];
        split.append(&text, 0.0, s.format.clone());
    }
    // What is copied has no more lines than the page.
    let mut g = lay(split);
    let m = std::sync::Arc::make_mut(&mut g);
    m.job = std::sync::Arc::new(job);
    m.rows.iter_mut().for_each(|r| r.ends_with_newline = false);
    g
}

/// The letters of the only line of `g`: (letter, where it starts, ends), with
/// the padding of the code they are the first or the last letter of.
fn letters(g: &egui::Galley) -> Vec<(char, f32, f32)> {
    let Some(row) = g.rows.first() else { return vec![] };
    let code: Vec<_> = g.job.sections.iter().filter(|s| s.format.background != Color32::TRANSPARENT).map(|s| s.byte_range.start.0..s.byte_range.end.0).collect();
    let pad = |on: bool| if on { 5.0 } else { 0.0 };
    let text = g.job.text.char_indices().zip(&row.row.glyphs);
    text.map(|((at, ch), gl)| {
        let (first, last) = (code.iter().any(|c| c.start == at), code.iter().any(|c| c.end == at + ch.len_utf8()));
        (ch, gl.pos.x - pad(first), gl.pos.x + gl.advance_width + pad(last))
    })
    .collect()
}

/// Whether a line may end after `a` (which follows `before`), before `b`.
fn may_break(before: Option<char>, a: char, b: char) -> bool {
    let closing = |c: char| "、。，．：；？！）」』】》〉…,.:;?!)]}%".contains(c);
    let opening = |c: char| "（「『【《〈([{".contains(c);
    if b == ' ' || closing(b) || opening(a) {
        return false;
    }
    a == ' ' || is_wide(a) || is_wide(b) || (a == '-' && b.is_alphabetic() && before.is_some_and(char::is_alphanumeric))
}

/// A Chinese character or punctuation mark.
fn is_wide(c: char) -> bool {
    ('\u{2E80}'..='\u{9FFF}').contains(&c) || ('\u{FF00}'..='\u{FFEF}').contains(&c)
}

/// (narrowest, widest) a text can be.
fn widths(ctx: &egui::Context, text: &Rich, face: &Face, c: &Colors) -> (f32, f32) {
    let g = galley(ctx, job(ctx, text, face, c, f32::INFINITY, None), face.line);
    let letters = letters(&g);
    let (mut min, mut from) = (0.0f32, 0.0);
    for (i, &(ch, start, end)) in letters.iter().enumerate() {
        let back = |n: usize| i.checked_sub(n).map(|k| letters[k].0);
        if back(1).is_none_or(|a| may_break(back(2), a, ch)) {
            from = start;
        }
        if ch != ' ' {
            min = min.max(end - from);
        }
    }
    (min, g.size().x)
}

/// Column widths like a web page's: between the narrowest and the widest
/// each can be, or in proportion to the widest if there is room to spare.
fn columns(min_max: &[(f32, f32)], room: f32) -> Vec<f32> {
    let (min, max) = min_max.iter().fold((0.0, 0.0), |a, m| (a.0 + m.0, a.1 + m.1));
    if max <= room {
        return min_max.iter().map(|m| m.1 * room / max.max(1.0)).collect();
    }
    let t = ((room - min) / (max - min).max(1.0)).clamp(0.0, 1.0);
    min_max.iter().map(|m| m.0 + (m.1 - m.0) * t).collect()
}

/// Lays the page out for a view `view` points wide, its text `k` times the
/// usual size.
pub fn lay_out(ctx: &egui::Context, doc: &Doc, view: f32, dark: bool, tc: bool, k: f32) -> Layout {
    let (font, ex) = (BODY * k, EX * k);
    let c = colors(dark);
    let width = (view.min(860.0 * k.max(1.0)) - 2.0 * PAD).max(120.0);
    let right = PAD + width;
    let body = Face { px: font, line: font * LINE, k, bold: false, color: c.fg, tc };
    let mut out = Layout::default();
    let (mut y, mut margin) = (28.0f32, 0.0f32);
    let mut first_h2 = true;
    let height = |text: &Rich, face: &Face, wrap: f32| {
        galley(ctx, job(ctx, text, face, &c, wrap, None), face.line).size().y.max(face.line)
    };
    for (block, b) in doc.blocks.iter().enumerate() {
        // Margins (above, below); the larger of two neighbours counts.
        let (above, below) = match b {
            Block::Anchor(_) => (0.0, 0.0),
            Block::Heading { level: 1, .. } => (0.0, 14.0),
            Block::Heading { level: 2, .. } => (40.0, 14.0),
            Block::Heading { level: 3, .. } => (30.0, 10.0),
            Block::Heading { level: 4, .. } => (24.0, 8.0),
            Block::Heading { .. } => (20.0, 8.0),
            Block::Text(_) => (0.0, 14.0),
            Block::List { .. } | Block::Code(_) => (font, font),
            Block::Table(_) | Block::Formula(_) | Block::Chart(_) => (0.0, 18.0),
        };
        if let Block::Anchor(id) = b {
            margin = margin.max(14.0);
            out.anchors.insert(id.clone(), y + margin);
            continue;
        }
        y += margin.max(above);
        margin = below;
        match b {
            Block::Anchor(_) => {}
            Block::Heading { level, id, text } => {
                if let Some(id) = id {
                    // `h3[id] { scroll-margin-top: 12px }`
                    out.anchors.insert(id.clone(), y - 12.0);
                }
                let i = (*level as usize).clamp(1, 5) - 1;
                let px = [22.0, 18.0, 15.5, 13.5, 13.5][i] * k;
                if *level == 2 && !std::mem::take(&mut first_h2) {
                    out.items.push(Item::Fill { rect: Rect::from_min_size(Pos2::new(PAD, y), Vec2::new(width, 1.0)), color: c.border, radius: 0.0 });
                    y += 19.0;
                }
                let face = Face { px, line: px * 1.3, k, bold: true, color: c.heads[i], tc };
                y = out.text(y, PAD, width, text, face, height(text, &face, width));
            }
            Block::Text(text) => {
                let face = Face { color: c.para, ..body };
                y = out.text(y, PAD, width, text, face, height(text, &face, width));
            }
            Block::List { ordered, items } => {
                const INDENT: f32 = 40.0;
                for (n, text) in items.iter().enumerate() {
                    if *ordered {
                        let mark = vec![Span { text: format!("{}. ", n + 1), ..Default::default() }];
                        let w = widths(ctx, &mark, &body, &c).1;
                        out.text(y, PAD + INDENT - w, w + 1.0, &mark, body, body.line);
                    } else {
                        out.items.push(Item::Dot { at: Pos2::new(PAD + INDENT - 11.5, y + 12.2 * k), color: c.fg });
                    }
                    y = out.text(y, PAD + INDENT, width - INDENT, text, body, height(text, &body, width - INDENT));
                }
            }
            Block::Table(rows) => {
                let cell = |cell: &Cell| Face { px: 12.5 * k, line: 12.5 * k * LINE, bold: cell.head, ..body };
                let n = rows.iter().map(Vec::len).max().unwrap_or(0);
                let mut min_max = vec![(0.0f32, 0.0f32); n];
                for row in rows {
                    for (m, t) in min_max.iter_mut().zip(row) {
                        let (lo, hi) = widths(ctx, &t.text, &cell(t), &c);
                        *m = (m.0.max(lo + 21.0), m.1.max(hi + 21.0));
                    }
                }
                let cols = columns(&min_max, width - 1.0);
                let top = y;
                for row in rows {
                    let heights = row.iter().zip(&cols).map(|(t, w)| height(&t.text, &cell(t), w - 20.98));
                    let h = heights.fold(0.0, f32::max) + 13.0;
                    if row.iter().any(|t| t.head) {
                        out.items.push(Item::Fill { rect: Rect::from_min_size(Pos2::new(PAD, y), Vec2::new(width, h)), color: c.panel, radius: 0.0 });
                    }
                    out.items.push(Item::Fill { rect: Rect::from_min_size(Pos2::new(PAD, y), Vec2::new(width, 1.0)), color: c.border, radius: 0.0 });
                    let mut x = PAD;
                    for (t, w) in row.iter().zip(&cols) {
                        let face = cell(t);
                        let gap = if t.right { (w - 21.0 - widths(ctx, &t.text, &face, &c).1).max(0.0) } else { 0.0 };
                        out.text(y + 7.0, x + 11.0 + gap, w - 20.98 - gap, &t.text, face, height(&t.text, &face, w - 20.98));
                        x += w;
                    }
                    y += h;
                }
                out.items.push(Item::Fill { rect: Rect::from_min_size(Pos2::new(PAD, y), Vec2::new(width, 1.0)), color: c.border, radius: 0.0 });
                y += 1.0;
                let mut x = PAD;
                for w in cols.iter().chain([&0.0]) {
                    out.items.push(Item::Fill { rect: Rect::from_min_max(Pos2::new(x, top), Pos2::new((x + 1.0).min(right), y)), color: c.border, radius: 0.0 });
                    x += w;
                }
            }
            Block::Code(text) => {
                let lines = text.lines().count().max(1) as f32;
                let rect = Rect::from_min_size(Pos2::new(PAD, y), Vec2::new(width, 24.0 + lines * body.line));
                out.items.push(Item::Fill { rect, color: c.code_bg, radius: 8.0 });
                let text = vec![Span { text: text.clone(), code: true, ..Default::default() }];
                // `pre code { background: none; padding: 0 }`
                out.text(y + 12.0, PAD + 14.0 - 5.0, width - 28.0 + 10.0, &text, body, lines * body.line);
                y = rect.bottom();
            }
            Block::Formula(m) => {
                let fit = (width / (m.w * ex)).min(1.0);
                let size = Vec2::new(m.w, m.h) * ex * fit;
                // On the baseline of a line of text, one line apart from both.
                let (asc, h) = metrics(ctx, crate::fonts::page(font, false, tc));
                let base = asc + 0.5 * (body.line - h);
                let (over, under) = (size.y - m.below * ex * fit, m.below * ex * fit);
                let at = y + font + base.max(over);
                let rect = Rect::from_min_size(Pos2::new(PAD + (width - size.x) / 2.0, at - over), size);
                out.items.push(Item::Formula { rect, block, color: c.fg });
                y = at + under.max(body.line - base) + font;
            }
            Block::Chart(charts) => {
                if let Some(ch) = charts.first() {
                    let fit = (width / ch.size.x).min(1.0);
                    let rect = Rect::from_min_size(Pos2::new(PAD, y), ch.size * fit);
                    out.items.push(Item::Chart { rect, block });
                    y = rect.bottom() + 6.3;
                }
            }
        }
    }
    out.height = y + margin + 80.0;
    out
}

impl Layout {
    /// Adds a text at `y`; returns where it ends.
    fn text(&mut self, y: f32, x: f32, wrap: f32, text: &Rich, face: Face, h: f32) -> f32 {
        self.items.push(Item::Text { rect: Rect::from_min_size(Pos2::new(x, y), Vec2::new(wrap, h)), text: text.clone(), face, wrap });
        y + h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<(String, String)> {
        let text = std::fs::read_to_string(crate::help_ref::help_file().expect("the help file")).unwrap();
        serde_json::from_str::<indexmap::IndexMap<String, String>>(&text).unwrap().into_iter().collect()
    }

    fn all(doc: &Doc) -> String {
        let rich = |r: &Rich| r.iter().map(|s| s.text.as_str()).collect::<String>();
        let one = |b: &Block| match b {
            Block::Heading { text, .. } | Block::Text(text) => rich(text),
            Block::List { items, .. } => items.iter().map(rich).collect(),
            Block::Table(rows) => rows.iter().flatten().map(|c| rich(&c.text)).collect(),
            Block::Code(s) => s.clone(),
            _ => String::new(),
        };
        doc.blocks.iter().map(one).collect()
    }

    fn squeeze(s: &str) -> String {
        s.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}').collect()
    }

    /// Nothing of the two pages is lost: not a word, a formula or a chart.
    #[test]
    fn the_pages_are_read_whole() {
        let pages = pages();
        assert_eq!(pages.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["en", "zh-tw"]);
        for (lang, html) in pages {
            let doc = read(&html);
            let count = |f: fn(&Block) -> bool| doc.blocks.iter().filter(|b| f(b)).count();
            assert_eq!(count(|b| matches!(b, Block::Table(_))), html.matches("<table").count(), "{lang}: tables");
            assert_eq!(count(|b| matches!(b, Block::Formula(_))), 10, "{lang}: formulas");
            assert_eq!(count(|b| matches!(b, Block::Chart(c) if c.len() == 2 && c[0].labels.len() > 5)), 2, "{lang}: charts");
            // The text of the page without its pictures, scripts and tags.
            let body = &html[html.find("<body").unwrap()..];
            let mut body = body.to_string();
            for tag in ["script", "svg", "mjx-container"] {
                while let Some(at) = body.find(&format!("<{tag}")) {
                    let end = at + element_end(&body[at..], tag);
                    body.replace_range(at..end, "");
                }
            }
            let want = squeeze(&unescape(&regex::Regex::new(r"(?s)<[^>]*>").unwrap().replace_all(&body, "")));
            let got = squeeze(&all(&doc));
            let same = want.chars().zip(got.chars()).take_while(|(a, b)| a == b).count();
            let from = |s: &str| s.chars().skip(same.saturating_sub(20)).take(60).collect::<String>();
            assert!(want == got, "{lang}: the page has {:?}, not {:?}", from(&want), from(&got));
        }
    }

    /// Every section has a place on the page, in the order of the page.
    #[test]
    fn every_section_can_be_scrolled_to() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        for (lang, html) in pages() {
            let doc = read(&html);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let lay = lay_out(ui.ctx(), &doc, 778.0, true, false, 1.0);
                for sid in crate::stats_catalog::SECTIONS {
                    let y = lay.anchors.get(&format!("statistics-{sid}"));
                    assert!(y.is_some_and(|y| *y > 1000.0 && *y < lay.height - 1000.0), "{lang}: {sid} is at {y:?}");
                }
                for (id, _) in doc.subs.values().flatten() {
                    assert!(lay.anchors.contains_key(&format!("statistics-{id}")), "{lang}: {id} is nowhere");
                }
            });
            out.textures_delta.clear(); // nothing is painted
        }
    }

    /// Lines end where a browser ends them, and copying them gives the text
    /// of the page.
    #[test]
    fn lines_break_like_in_a_browser() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let code = |s: &str| Span { text: s.into(), code: true, ..Default::default() };
        let plain = |s: &str| Span { text: s.into(), ..Default::default() };
        let c = colors(true);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let lines = |text: &Rich, wrap: f32| {
                let face = Face { px: BODY, line: BODY * LINE, k: 1.0, bold: false, color: c.fg, tc: false };
                let g = galley(ui.ctx(), job(ui.ctx(), text, &face, &c, wrap, None), face.line);
                let whole: String = text.iter().map(|s| s.text.as_str()).collect();
                assert_eq!(g.text(), whole);
                let rows: Vec<String> = g.rows.iter().map(|r| r.row.glyphs.iter().map(|g| g.chr).collect()).collect();
                assert_eq!(rows.concat(), whole);
                assert!(g.rows.iter().all(|r| r.row.size.x <= wrap + 0.6), "too wide: {rows:?}");
                (rows, g.size().y)
            };
            // After a Chinese comma, never inside a name.
            let names = [code("crit_path"), plain("、"), code("preempt_matrix"), plain("、"), code("ready_gap")];
            for wrap in [130.0, 150.0, 200.0, 240.0] {
                let (rows, _) = lines(&names.to_vec(), wrap);
                assert!(rows.len() > 1);
                assert!(rows[..rows.len() - 1].iter().all(|r| r.ends_with('、')), "{rows:?}");
            }
            // A line that ends before code has no empty box of code at its end.
            let text = vec![plain("before the "), code("names")];
            let face = Face { px: BODY, line: BODY * LINE, k: 1.0, bold: false, color: c.fg, tc: false };
            let g = galley(ui.ctx(), job(ui.ctx(), &text, &face, &c, 90.0, None), face.line);
            let last = g.rows[0].row.glyphs.last().unwrap();
            assert_eq!(g.rows.len(), 2);
            assert!(g.rows[0].row.size.x <= last.pos.x + last.advance_width + 1.5, "{:?} after {last:?}", g.rows[0].row.size);
            // No line starts with a comma or a full stop.
            for wrap in (60..200).step_by(7) {
                let (rows, _) = lines(&vec![plain("這些樣本彼此相關，但不能互相取代。例如，離開時間。")], wrap as f32);
                assert!(rows.iter().all(|r| !r.starts_with(['，', '。'])), "{rows:?}");
            }
            // Words, and what a hyphen joins.
            assert_eq!(lines(&vec![plain("a well-known fact")], 55.0).0, ["a well-", "known ", "fact"]);
            // A line with code in it is half a point taller.
            let (rows, h) = lines(&vec![code("x"), plain(" and then some more words")], 100.0);
            assert!((h - rows.len() as f32 * BODY * LINE - 0.5).abs() < 0.01, "{h} for {rows:?}");
        });
        out.textures_delta.clear(); // nothing is painted
    }
}
