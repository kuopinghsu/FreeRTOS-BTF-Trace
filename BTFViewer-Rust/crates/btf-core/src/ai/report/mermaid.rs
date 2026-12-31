//! `ai_mermaid.py`: a mermaid `sequenceDiagram` / `flowchart` / `graph`
//! subset drawn as SVG without a JS engine, for the HTML report (and the
//! same layout rules as the chat pane and `web/src/utils/aiMermaid.js`).
use super::pyx::{
    b64encode, b64encode_urlsafe_nopad, btf_highlight_href, btf_jump_href, clen, py_hypot, slice, CI_I, NWS, WS,
};
use crate::ai::evidence::pyv::splitlines;
use crate::ai::pyjson::float_repr as fr;
use crate::compare::pyfmt::{html_escape, lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

fn re(p: String) -> Regex {
    Regex::new(&p).expect("mermaid regex")
}

static PARTICIPANT_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"(?i)^(?:part{CI_I}c{CI_I}pant|actor){WS}+({NWS}+)(?:{WS}+as{WS}+(.+))?$")));
/// The sender is the shortest match, so the arrow of `H-->>L` keeps its
/// dashes; `+` / `-` before the receiver (activation marks) are not part of
/// its name.
static ARROW_RE: Lazy<Regex> = Lazy::new(|| {
    re(format!(r"^({NWS}+?){WS}*(-->>|->>|->|--x|-x|-->){WS}*[+-]?([^\s\x1c-\x1f+\->:]{NWS}*){WS}*:{WS}*(.*)$"))
});
static NOTE_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"(?i)^Note{WS}+(?:over|left of|r{CI_I}ght of){WS}+([^:]+):{WS}*(.*)$")));
/// A flowchart line is `node (link node)*`. A label may be quoted
/// (`A["SM[46]"]`) and a square one may hold a task id (`A[SM[46]]`).
/// Two-character brackets (`((circle))`, `([stadium])`, `[(database)]`) are
/// tried first, and a class (`:::hot`) may follow any of them.
static NODE_RE: Lazy<Regex> = Lazy::new(|| {
    let shapes = [
        r#"\({2,3}("[^"]*"|(?:[^()]|\([^()]*\))+)\){2,3}"#,
        r#"\(\[("[^"]*"|(?:[^\[\]]|\[[^\[\]]*\])+)\]\)"#,
        r#"\[\(("[^"]*"|(?:[^()]|\([^()]*\))+)\)\]"#,
        r#"\[("[^"]*"|(?:[^\[\]]|\[[^\[\]]*\])+|[^\]]+)\]"#,
        r#"\(("[^"]*"|[^\)]+)\)"#,
        r#"\{\{("[^"]*"|[^}]+)\}\}"#,
        r#"\{("[^"]*"|[^}]+)\}"#,
    ]
    .join("|");
    re(format!(r"^([A-Za-z0-9_]+){WS}*(?:{shapes})?{WS}*(?::::[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*{WS}*)?"))
});
static FLOW_AND_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^&{WS}*")));
/// A line with a link, whether or not `flow_line` can read it.
static FLOW_ARROW_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"^[^\s\x1c-\x1f-].*?(?:-->|\.->|==>|---|--[xo]{WS}|~~~)")));
static FLOW_KEYWORD_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"(?i)^(?:subgraph|style|classdef|class|linkstyle|click|direction){WS}")));
static LINK_RE: Lazy<Regex> = Lazy::new(|| {
    re(format!(r"^(?:(?:-->|-\.->|==>|---)(?:{WS}*\|([^|]+)\|)?|--{WS}+(.+?){WS}+-->){WS}*"))
});
static BREAK_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)<br{WS}*/?>")));
static JUMP_RE: Lazy<Regex> = Lazy::new(|| re(r"jump:([0-9]+(?:\.[0-9]+)?)".into()));
static GRAPH_NODE_ID_RE: Lazy<Regex> = Lazy::new(|| re(r"^[A-Za-z]\d{0,3}$".into()));
static TASK_ID_RE: Lazy<Regex> = Lazy::new(|| re(r"\[[0-9]+\]|\[[0-9a-fA-FxX]+\]".into()));
static CORE_LABEL_RE: Lazy<Regex> = Lazy::new(|| re(r"(?i)^Core[_\s\x1c-\x1f]?\d+$".into()));
static TASK_TOKEN_RE: Lazy<Regex> = Lazy::new(|| re(r"^[A-Za-z][A-Za-z0-9_.\-]{0,47}$".into()));
static WS_RUN_RE: Lazy<Regex> = Lazy::new(|| re(format!("{WS}+")));
static WIDTH_RE: Lazy<Regex> = Lazy::new(|| re(r#"\bwidth="(\d+(?:\.\d+)?)""#.into()));

/// `group(n) or ""`.
fn g<'a>(c: &regex::Captures<'a>, n: usize) -> &'a str {
    c.get(n).map_or("", |m| m.as_str())
}

/// The first non-empty of the groups (`m.group(a) or m.group(b) or …`).
fn first<'a>(c: &regex::Captures<'a>, groups: &[usize]) -> &'a str {
    groups.iter().map(|&n| g(c, n)).find(|s| !s.is_empty()).unwrap_or("")
}

/// `_plain_label(text)`: a label without its quotes and line-break tags.
fn plain_label(text: &str) -> String {
    let s = strip(text);
    let s = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s);
    strip(&BREAK_RE.replace_all(s, " ")).to_string()
}

/// `(id, label)`
type FlowNode<'a> = (&'a str, String);
/// `(from, to, label)`
type FlowEdge<'a> = (&'a str, &'a str, String);

/// `_flow_line(line)`: the nodes and the edges of one flowchart line; empty
/// when it is neither.
fn flow_line(line: &str) -> (Vec<FlowNode<'_>>, Vec<FlowEdge<'_>>) {
    let (mut nodes, mut edges, mut rest) = (Vec::new(), Vec::new(), line);
    // `A & B --> C & D` links every node of one group to every node of the next.
    let (mut before, mut group, mut link): (Vec<&str>, Vec<&str>, String) = Default::default();
    loop {
        let Some(nm) = NODE_RE.captures(rest) else { return Default::default() };
        let id = nm.get(1).map_or("", |m| m.as_str());
        nodes.push((id, plain_label(first(&nm, &[2, 3, 4, 5, 6, 7, 8]))));
        group.push(id);
        rest = &rest[nm[0].len()..];
        if let Some(also) = FLOW_AND_RE.find(rest) {
            rest = &rest[also.end()..];
            continue;
        }
        edges.extend(before.iter().flat_map(|&a| group.iter().map(move |&b| (a, b))).map(|(a, b)| (a, b, link.clone())));
        if rest.is_empty() {
            break;
        }
        let Some(lm) = LINK_RE.captures(rest) else { return Default::default() };
        link = plain_label(first(&lm, &[1, 2]));
        before = std::mem::take(&mut group);
        rest = &rest[lm[0].len()..];
    }
    if edges.is_empty() && nodes[0].0 == "end" && nodes[0].1.is_empty() {
        return Default::default(); // closes a subgraph
    }
    (nodes, edges)
}

/// `f"{x:.1f}"`.
fn f1(x: f64) -> String {
    format!("{x:.1}")
}

/// `f"{x:.0f}"`.
fn f0(x: f64) -> String {
    format!("{x:.0}")
}

/// `_esc(text)`: `html.escape(text, quote=True)`.
fn esc(s: &str) -> String {
    html_escape(s)
}

/// `mermaid_palette(is_dark)`.
struct Palette {
    bg: &'static str,
    lane: &'static str,
    node_fill: &'static str,
    node_stroke: &'static str,
    node_text: &'static str,
    edge: &'static str,
    edge_label: &'static str,
    arrow: &'static str,
    msg: &'static str,
    note_fill: &'static str,
    note_stroke: &'static str,
    note_text: &'static str,
}

fn palette(is_dark: bool) -> Palette {
    if is_dark {
        Palette {
            bg: "#12161d",
            lane: "#3a4658",
            node_fill: "#1e3348",
            node_stroke: "#5b9bd5",
            node_text: "#dbe2ea",
            edge: "#5b9bd5",
            edge_label: "#c5d0dc",
            arrow: "#6fbf9a",
            msg: "#a8b4c4",
            note_fill: "#2a2418",
            note_stroke: "#c9a227",
            note_text: "#e6d48a",
        }
    } else {
        Palette {
            bg: "#F7F9FC",
            lane: "#C0C8D4",
            node_fill: "#E8F1FA",
            node_stroke: "#0066CC",
            node_text: "#1E1E1E",
            edge: "#0066CC",
            edge_label: "#333333",
            arrow: "#166534",
            msg: "#444444",
            note_fill: "#FFF8E6",
            note_stroke: "#9a4d00",
            note_text: "#5c3d00",
        }
    }
}

/// `actionable_diagram_highlight(label)`: a task id, core name or short
/// token a diagram label can highlight (prose labels give `None`).
pub fn actionable_diagram_highlight(label: &str) -> Option<String> {
    let text = JUMP_RE.replace_all(label, "");
    let text = WS_RUN_RE.replace_all(strip(&text), " ");
    let text = strip(&text).trim_matches(|c| matches!(c, ' ' | '·' | ',' | '-'));
    if text.is_empty() || GRAPH_NODE_ID_RE.is_match(text) {
        return None;
    }
    if TASK_ID_RE.is_match(text) || CORE_LABEL_RE.is_match(text) {
        return Some(text.to_string());
    }
    if text.contains(' ') || clen(text) > 48 {
        return None;
    }
    TASK_TOKEN_RE.is_match(text).then(|| text.to_string())
}

/// `_note_box_w(note)`.
fn note_box_w(note: &str) -> f64 {
    (16 + 6 * clen(note).min(36)).min(200) as f64
}

/// `_svg_arrowhead(x1, y1, x2, y2, color)`: a triangle at `(x2, y2)`.
fn svg_arrowhead(x1: f64, y1: f64, x2: f64, y2: f64, color: &str) -> String {
    let size = 8.0;
    let (dx, dy) = (x2 - x1, y2 - y1);
    let h = py_hypot(dx, dy);
    let length = if h == 0.0 { 1.0 } else { h };
    let (ux, uy) = (dx / length, dy / length);
    let (bx, by) = (x2 - ux * size, y2 - uy * size);
    let (px, py) = (-uy * size * 0.45, ux * size * 0.45);
    format!(
        "<polygon points=\"{},{} {},{} {},{}\" fill=\"{color}\"/>",
        f1(x2),
        f1(y2),
        f1(bx + px),
        f1(by + py),
        f1(bx - px),
        f1(by - py)
    )
}

/// `mermaid_link_targets(source)`: `(kind, value)` pairs, jump times first,
/// then the labels that can be highlighted.
pub fn mermaid_link_targets(source: &str) -> Vec<(&'static str, String)> {
    let mut found: Vec<(&'static str, String)> = Vec::new();
    let mut seen: HashSet<(&'static str, String)> = HashSet::new();
    for m in JUMP_RE.captures_iter(source) {
        let key = ("jump", g(&m, 1).to_string());
        if seen.insert(key.clone()) {
            found.push(key);
        }
    }
    let mut add_hl = |label: &str, found: &mut Vec<(&'static str, String)>| {
        if let Some(target) = actionable_diagram_highlight(label) {
            let key = ("highlight", target);
            if seen.insert(key.clone()) {
                found.push(key);
            }
        }
    };
    for line in splitlines(source, false) {
        let s = strip(&line).trim_end_matches(';');
        let low = lower(s);
        if s.is_empty() || ["graph ", "flowchart ", "sequencediagram", "%%"].iter().any(|p| low.starts_with(p)) {
            continue;
        }
        if let Some(pm) = PARTICIPANT_RE.captures(s) {
            let label = plain_label(g(&pm, 2));
            add_hl(if label.is_empty() { g(&pm, 1) } else { &label }, &mut found);
            continue;
        }
        // Display labels only; bare ids (F, C0) are not timeline targets.
        for (_, label) in flow_line(s).0 {
            add_hl(&label, &mut found);
        }
    }
    found
}

/// `mermaid_node_action(label)`: what a click on a node does, `jump` when
/// the label holds `jump:TIME`, else `highlight`.
fn node_action(label: &str) -> (&'static str, String) {
    let text = strip(label);
    match JUMP_RE.captures(text) {
        Some(m) => ("jump", g(&m, 1).to_string()),
        None => ("highlight", text.to_string()),
    }
}

/// `_node_href_attr(label)`.
fn node_href_attr(label: &str) -> String {
    let (kind, value) = node_action(label);
    let href = if kind == "jump" { btf_jump_href(&value) } else { btf_highlight_href(&value) };
    format!(" href=\"{}\"", html_escape(&href))
}

/// A box to click in a diagram, in SVG units.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// `jump` or `highlight`.
    pub kind: &'static str,
    pub value: String,
}

/// `mermaid_hit_regions(source)`.
pub fn mermaid_hit_regions(source: &str) -> Vec<Hit> {
    let text = strip(source);
    let first = first_line(text);
    let hit = |label: &str, x: f64, y: f64, w: f64, h: f64| {
        let (kind, value) = node_action(label);
        Hit { x: x - w / 2.0, y, w, h, kind, value }
    };
    if first.starts_with("sequencediagram") {
        let Some(q) = sequence_geom(text) else { return vec![] };
        return q.seq.participants.iter().zip(&q.xs).map(|((_, label), &x)| hit(label, x, q.top - 14.0, q.box_w, 28.0)).collect();
    }
    if first.starts_with("graph ") || first.starts_with("flowchart ") {
        let Some(f) = flowchart_geom(text) else { return vec![] };
        let boxes = f.fc.labels.iter().zip(f.pos.iter().zip(&f.sizes));
        return boxes.map(|(label, (&(x, y), (w, h, _)))| hit(label, x, y - h / 2.0, *w, *h)).collect();
    }
    vec![]
}

/// The dialect of a stripped source: its first line that is neither empty
/// nor a `%%` comment, lower-cased.
fn first_line(text: &str) -> String {
    for line in splitlines(text, false) {
        let s = strip(&line);
        if !s.is_empty() && !s.starts_with("%%") {
            return lower(s);
        }
    }
    String::new()
}

/// `mermaid_to_svg(source, interactive=, is_dark=)`: the SVG, or `""` when
/// the dialect is not supported. `font_family` is Python's
/// `_svg_sans_family()` (the installed UI face).
pub fn mermaid_to_svg(source: &str, interactive: bool, is_dark: bool, font_family: &str) -> String {
    let text = strip(source);
    if text.is_empty() {
        return String::new();
    }
    let first = first_line(text);
    if first.starts_with("sequencediagram") {
        return sequence_svg(text, interactive, is_dark, font_family);
    }
    if first.starts_with("graph ") || first.starts_with("flowchart ") {
        return flowchart_svg(text, interactive, is_dark, font_family);
    }
    String::new()
}

/// `mermaid_zoom_token(source)`.
pub fn mermaid_zoom_token(source: &str) -> String {
    b64encode_urlsafe_nopad(source.as_bytes())
}

/// `mermaid_block_html(source, as_img=, zoomable=, is_dark=)`. With
/// `as_img` Python rasterises the SVG through Qt; this port writes what
/// Python writes when that is not available, the SVG as a data-URI image.
pub fn mermaid_block_html(source: &str, as_img: bool, zoomable: bool, is_dark: bool, font_family: &str) -> String {
    let svg = mermaid_to_svg(source, !as_img, is_dark, font_family);
    if svg.is_empty() {
        return format!("<pre><code class=\"language-mermaid\">{}</code></pre>", html_escape(source));
    }
    let mut fig = if as_img {
        let size_attr = WIDTH_RE.captures(&svg).map_or(String::new(), |w| format!(" width=\"{}\"", g(&w, 1)));
        format!(
            "<img class=\"ai-mermaid-img\" alt=\"mermaid diagram\"{size_attr} src=\"data:image/svg+xml;base64,{}\">",
            b64encode(svg.as_bytes())
        )
    } else {
        format!("<div class=\"ai-mermaid-svg\">{svg}</div>")
    };
    if zoomable {
        fig = format!(
            "<a href=\"btfmermaid:zoom/{}\" class=\"ai-mermaid-zoom\" title=\"Open larger view\">{fig}</a>",
            html_escape(&mermaid_zoom_token(source))
        );
    }
    format!("<div class=\"ai-mermaid\">{fig}{}</div>", link_row_html(source))
}

/// `_link_row_html(source)`.
fn link_row_html(source: &str) -> String {
    let parts: Vec<String> = mermaid_link_targets(source)
        .iter()
        .map(|(kind, value)| {
            let e = html_escape(value);
            if *kind == "jump" {
                format!("<a href=\"{}\" class=\"ai-jump\">jump:{e}</a>", html_escape(&btf_jump_href(value)))
            } else {
                format!("<a href=\"{}\" class=\"ai-hl\">{e}</a>", html_escape(&btf_highlight_href(value)))
            }
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("<p class=\"ai-mermaid-links\">{}</p>", parts.join(" · "))
    }
}

// ---- sequence diagrams --------------------------------------------------------------

enum Row {
    Arrow { src: String, dst: String, arrow: String, msg: String },
    Note { who: String, text: String },
}

#[derive(Default)]
struct Sequence {
    participants: Vec<(String, String)>,
    index: HashMap<String, usize>,
    rows: Vec<Row>,
}

impl Sequence {
    /// `_ensure(pid, label)`.
    fn ensure(&mut self, pid: &str, label: Option<&str>) {
        let key = strip(pid);
        if key.is_empty() {
            return;
        }
        let label = label.filter(|l| !l.is_empty());
        match self.index.get(key) {
            None => {
                self.index.insert(key.to_string(), self.participants.len());
                let lab = strip(label.unwrap_or(key));
                self.participants.push((key.to_string(), (if lab.is_empty() { key } else { lab }).to_string()));
            }
            Some(&i) => {
                if let Some(l) = label {
                    let l = strip(l);
                    if !l.is_empty() {
                        self.participants[i].1 = l.to_string();
                    }
                }
            }
        }
    }
}

/// `_parse_sequence(source)`.
fn parse_sequence(source: &str) -> Sequence {
    let mut seq = Sequence::default();
    for raw in splitlines(source, false) {
        let line = strip(&raw);
        let low = lower(line);
        if line.is_empty() || low == "sequencediagram" || low == "autonumber" || low.starts_with("title ") {
            continue;
        }
        if let Some(pm) = PARTICIPANT_RE.captures(line) {
            seq.ensure(g(&pm, 1), Some(&plain_label(g(&pm, 2))));
            continue;
        }
        if let Some(am) = ARROW_RE.captures(line) {
            seq.ensure(g(&am, 1), None);
            seq.ensure(g(&am, 3), None);
            seq.rows.push(Row::Arrow {
                src: g(&am, 1).to_string(),
                dst: g(&am, 3).to_string(),
                arrow: g(&am, 2).to_string(),
                msg: plain_label(g(&am, 4)),
            });
            continue;
        }
        if let Some(nm) = NOTE_RE.captures(line) {
            let who = strip(g(&nm, 1).split(',').next().unwrap_or("")).to_string();
            if who.is_empty() {
                continue;
            }
            seq.ensure(&who, None);
            seq.rows.push(Row::Note { who, text: plain_label(g(&nm, 2)) });
        }
    }
    seq
}

/// Where a sequence diagram's boxes are.
struct SequenceGeom {
    seq: Sequence,
    box_w: f64,
    top: f64,
    row_h: f64,
    width: f64,
    height: f64,
    xs: Vec<f64>,
}

/// `_sequence_geom(source)`.
fn sequence_geom(source: &str) -> Option<SequenceGeom> {
    let seq = parse_sequence(source);
    if seq.participants.is_empty() {
        return None;
    }
    let (box_w, col_w, top, row_h) = (120.0f64, 150.0f64, 32.0f64, 40.0f64);
    let mut half = box_w / 2.0;
    for row in &seq.rows {
        if let Row::Note { text, .. } = row {
            half = half.max(note_box_w(text) / 2.0);
        }
    }
    let pad = half + 16.0;
    let n = seq.participants.len();
    let width = pad * 2.0 + (n.max(1) - 1) as f64 * col_w;
    let height = top + 36.0 + seq.rows.len().max(1) as f64 * row_h + 24.0;
    let xs = (0..n).map(|i| pad + i as f64 * col_w).collect();
    Some(SequenceGeom { seq, box_w, top, row_h, width, height, xs })
}

/// `_sequence_svg(source, interactive=, is_dark=)`.
fn sequence_svg(source: &str, interactive: bool, is_dark: bool, font_family: &str) -> String {
    let Some(SequenceGeom { seq, box_w, top, row_h, width, height, xs }) = sequence_geom(source) else { return String::new() };
    let fam = esc(font_family);
    let pal = palette(is_dark);

    let (w0, h0) = (f0(width), f0(height));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w0}\" height=\"{h0}\" viewBox=\"0 0 {w0} {h0}\" class=\"ai-mermaid-seq\"><rect x=\"0\" y=\"0\" width=\"{w0}\" height=\"{h0}\" fill=\"{}\"/>",
        pal.bg
    );
    for (i, (_pid, label)) in seq.participants.iter().enumerate() {
        let x = xs[i];
        let bx = x - box_w / 2.0;
        let href = if interactive { node_href_attr(label) } else { String::new() };
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-dasharray=\"4 3\"/>",
            fr(x),
            fr(top + 22.0),
            fr(x),
            fr(height - 12.0),
            pal.lane
        ));
        out.push_str(&format!(
            "<a{href}><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"28\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/><text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"11\" font-family=\"{fam}\">{}</text></a>",
            fr(bx),
            fr(top - 14.0),
            fr(box_w),
            pal.node_fill,
            pal.node_stroke,
            fr(x),
            fr(top + 5.0),
            pal.node_text,
            esc(slice(label, 0, Some(28)))
        ));
    }
    let mut y = top + 44.0;
    for row in &seq.rows {
        match row {
            Row::Arrow { src, dst, arrow, msg } => {
                let (x1, x2) = (xs[seq.index[src]], xs[seq.index[dst]]);
                let dashed = if arrow.starts_with("--") { " stroke-dasharray=\"5 3\"" } else { "" };
                let tip = if x2 >= x1 { 8.0 } else { -8.0 };
                out.push_str(&format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"1.4\"{dashed}/>",
                    fr(x1),
                    fr(y),
                    fr(x2 - tip),
                    fr(y),
                    pal.arrow
                ));
                out.push_str(&svg_arrowhead(x1, y, x2, y, pal.arrow));
                out.push_str(&format!(
                    "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"10\" font-family=\"{fam}\">{}</text>",
                    fr((x1 + x2) / 2.0),
                    fr(y - 6.0),
                    pal.msg,
                    esc(slice(msg, 0, Some(48)))
                ));
            }
            Row::Note { who, text } => {
                let x = xs[seq.index[who]];
                let nw = note_box_w(text);
                out.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"28\" rx=\"3\" fill=\"{}\" stroke=\"{}\"/><text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"10\" font-family=\"{fam}\">{}</text>",
                    fr(x - nw / 2.0),
                    fr(y - 16.0),
                    fr(nw),
                    pal.note_fill,
                    pal.note_stroke,
                    fr(x),
                    fr(y + 3.0),
                    pal.note_text,
                    esc(slice(text, 0, Some(40)))
                ));
            }
        }
        y += row_h;
    }
    out.push_str("</svg>");
    out
}

// ---- flowcharts ---------------------------------------------------------------------

#[derive(Default)]
struct Flowchart {
    /// Node labels, in first-seen order.
    order: Vec<String>,
    labels: Vec<String>,
    index: HashMap<String, usize>,
    /// `(src, dst, label)` by node index.
    edges: Vec<(usize, usize, String)>,
}

impl Flowchart {
    /// `_add_node(nid, label)`; the node's index (`None` for an empty id).
    fn add_node(&mut self, nid: &str, label: &str) -> Option<usize> {
        let key = strip(nid);
        if key.is_empty() {
            return None;
        }
        match self.index.get(key) {
            None => {
                let lab = strip(if label.is_empty() { key } else { label });
                self.index.insert(key.to_string(), self.order.len());
                self.order.push(key.to_string());
                self.labels.push((if lab.is_empty() { key } else { lab }).to_string());
                Some(self.order.len() - 1)
            }
            Some(&i) => {
                if !label.is_empty() {
                    self.labels[i] = strip(label).to_string();
                }
                Some(i)
            }
        }
    }
}

/// `_parse_flowchart(source)`.
fn parse_flowchart(source: &str) -> Flowchart {
    let mut fc = Flowchart::default();
    for raw in splitlines(source, false) {
        let line = strip(&raw).trim_end_matches(';');
        let low = lower(line);
        if line.is_empty() || low.starts_with("graph ") || low.starts_with("flowchart ") {
            continue;
        }
        if line.starts_with("%%") || low.starts_with("style ") {
            continue;
        }
        let (nodes, edges) = flow_line(line);
        if nodes.is_empty() && FLOW_ARROW_RE.is_match(line) && !FLOW_KEYWORD_RE.is_match(line) {
            return Flowchart::default(); // better the source than a diagram without this link
        }
        for (id, label) in &nodes {
            fc.add_node(id, label);
        }
        let linked: Vec<_> = edges.into_iter().map(|(a, b, label)| (fc.index[a], fc.index[b], label)).collect();
        fc.edges.extend(linked);
    }
    fc
}

/// `wrap_node_label(label, max_chars=22)`: word-wrap a node label; a word
/// longer than a line is cut.
pub fn wrap_node_label(label: &str, max_chars: usize) -> Vec<String> {
    let text = WS_RUN_RE.replace_all(label, " ");
    let text = strip(&text);
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let mut word: Vec<char> = word.chars().collect();
        while word.len() > max_chars {
            let used = clen(&cur) + usize::from(!cur.is_empty());
            let mut room = max_chars as i64 - used as i64;
            if room < 1 {
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                room = max_chars as i64;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            let room = room as usize;
            cur.extend(word[..room].iter());
            word.drain(..room);
            lines.push(std::mem::take(&mut cur));
        }
        if word.is_empty() {
            continue;
        }
        let word: String = word.into_iter().collect();
        let trial = if cur.is_empty() { word.clone() } else { format!("{cur} {word}") };
        if clen(&trial) <= max_chars {
            cur = trial;
        } else {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            cur = word;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        vec![String::new()]
    } else {
        lines
    }
}

/// `_node_box_size(label)`: `(width, height, wrapped lines)`.
fn node_box_size(label: &str) -> (f64, f64, Vec<String>) {
    let lines = wrap_node_label(label, 22);
    let longest = lines.iter().map(|l| clen(l)).max().unwrap_or(0);
    let bw = (14.0 + 6.6 * longest as f64).min(156.0).max(72.0);
    let bh = 10.0 * 2.0 + 14.0 * lines.len().max(1) as f64;
    (bw, bh, lines)
}

/// `_node_ray_r(bw, bh, ux, uy)`: centre to the ellipse around the box.
fn node_ray_r(bw: f64, bh: f64, ux: f64, uy: f64) -> f64 {
    let (hw, hh) = (bw / 2.0 + 2.0, bh / 2.0 + 2.0);
    let d = py_hypot(ux * hh, uy * hw);
    (hw * hh) / if d == 0.0 { 1.0 } else { d }
}

/// Where a flowchart's nodes are.
struct FlowchartGeom {
    fc: Flowchart,
    pos: Vec<(f64, f64)>,
    /// Width, height and wrapped label of each node.
    sizes: Vec<(f64, f64, Vec<String>)>,
    width: f64,
    height: f64,
}

/// `_flowchart_geom(source)`.
fn flowchart_geom(source: &str) -> Option<FlowchartGeom> {
    let fc = parse_flowchart(source);
    let n = fc.order.len();
    if n == 0 {
        return None;
    }
    let sizes: Vec<(f64, f64, Vec<String>)> = fc.labels.iter().map(|l| node_box_size(l)).collect();
    let cols = n.clamp(1, 4);
    let max_bw = sizes.iter().map(|s| s.0).fold(f64::MIN, f64::max);
    let col_w = (max_bw + 24.0).max(160.0);
    let nrows = (n - 1) / cols + 1;
    let mut row_h = vec![0.0f64; nrows];
    for (i, s) in sizes.iter().enumerate() {
        row_h[i / cols] = row_h[i / cols].max(s.1);
    }
    let pad = max_bw / 2.0 + 18.0;
    let mut row_cy = vec![0.0f64; nrows];
    let mut y = 36.0f64;
    for r in 0..nrows {
        row_cy[r] = y + row_h[r] / 2.0;
        y += row_h[r] + 28.0;
    }
    let pos: Vec<(f64, f64)> = (0..n).map(|i| (pad + (i % cols) as f64 * col_w, row_cy[i / cols])).collect();
    let right = (0..n).map(|i| pos[i].0 + sizes[i].0 / 2.0).fold(f64::MIN, f64::max);
    Some(FlowchartGeom { fc, pos, sizes, width: right + pad, height: (y - 28.0) + 24.0 })
}

/// `_flowchart_svg(source, interactive=, is_dark=)` (with
/// `_flowchart_edge_paths`).
fn flowchart_svg(source: &str, interactive: bool, is_dark: bool, font_family: &str) -> String {
    let Some(FlowchartGeom { fc, pos, sizes, width, height }) = flowchart_geom(source) else { return String::new() };
    let fam = esc(font_family);
    let pal = palette(is_dark);

    let (w0, h0) = (f0(width), f0(height));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w0}\" height=\"{h0}\" viewBox=\"0 0 {w0} {h0}\" class=\"ai-mermaid-flow\"><rect x=\"0\" y=\"0\" width=\"{w0}\" height=\"{h0}\" fill=\"{}\"/>",
        pal.bg
    );
    // Reverse edges are set apart so A→B and B→A labels do not stack.
    let pairs: HashSet<(usize, usize)> = fc.edges.iter().map(|e| (e.0, e.1)).collect();
    for (src, dst, label) in &fc.edges {
        let ((x1, y1), (x2, y2)) = (pos[*src], pos[*dst]);
        let (dx, dy) = (x2 - x1, y2 - y1);
        let h = py_hypot(dx, dy);
        let length = if h == 0.0 { 1.0 } else { h };
        let (ux, uy) = (dx / length, dy / length);
        let (nx, ny) = (-uy, ux);
        let sep = if pairs.contains(&(*dst, *src)) { 12.0 } else { 0.0 };
        let (ox, oy) = (nx * sep, ny * sep);
        let src_r = node_ray_r(sizes[*src].0, sizes[*src].1, ux, uy);
        let dst_r = node_ray_r(sizes[*dst].0, sizes[*dst].1, ux, uy);
        let (sx, sy) = (x1 + ux * src_r + ox, y1 + uy * src_r + oy);
        let (ex, ey) = (x2 - ux * dst_r + ox, y2 - uy * dst_r + oy);
        let extra = if sep != 0.0 { 10.0 } else { 8.0 };
        let (lx, ly) = ((sx + ex) / 2.0 + nx * extra, (sy + ey) / 2.0 + ny * extra);
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"1.3\"/>",
            f1(sx),
            f1(sy),
            f1(ex),
            f1(ey),
            pal.edge
        ));
        out.push_str(&svg_arrowhead(sx, sy, ex, ey, pal.edge));
        if !label.is_empty() {
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"10\" font-family=\"{fam}\">{}</text>",
                f1(lx),
                f1(ly),
                pal.edge_label,
                esc(slice(label, 0, Some(16)))
            ));
        }
    }
    for (i, (bw, bh, lines)) in sizes.iter().enumerate() {
        let (x, y) = pos[i];
        let href = if interactive { node_href_attr(&fc.labels[i]) } else { String::new() };
        let y0 = y - bh / 2.0 + 10.0 + 11.0;
        // One <text> per line: Qt's SVG renderer ignores <tspan>.
        let labels: String = lines
            .iter()
            .enumerate()
            .map(|(k, line)| {
                format!(
                    "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"11\" font-family=\"{fam}\">{}</text>",
                    f1(x),
                    f1(y0 + k as f64 * 14.0),
                    pal.node_text,
                    esc(line)
                )
            })
            .collect();
        out.push_str(&format!(
            "<a{href}><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>{labels}</a>",
            f1(x - bw / 2.0),
            f1(y - bh / 2.0),
            f1(*bw),
            f1(*bh),
            pal.node_fill,
            pal.node_stroke
        ));
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_labels() {
        assert_eq!(wrap_node_label("", 22), vec![""]);
        assert_eq!(wrap_node_label("  a   b ", 22), vec!["a b"]);
        assert_eq!(wrap_node_label("alpha beta gamma delta epsilon", 12), vec!["alpha beta", "gamma delta", "epsilon"]);
        assert_eq!(wrap_node_label("ab abcdefghij", 5), vec!["ab ab", "cdefg", "hij"]);
        assert_eq!(wrap_node_label("abcd abcdefghij", 5), vec!["abcd", "abcde", "fghij"]);
    }

    #[test]
    fn highlight_targets() {
        assert_eq!(actionable_diagram_highlight("Low[266] (Core 0)").as_deref(), Some("Low[266] (Core 0)"));
        assert_eq!(actionable_diagram_highlight("core_1").as_deref(), Some("core_1"));
        assert_eq!(actionable_diagram_highlight("C3"), None);
        assert_eq!(actionable_diagram_highlight("a prose finding"), None);
        assert_eq!(actionable_diagram_highlight("CS20 jump:12 ·").as_deref(), Some("CS20"));
    }

    #[test]
    fn unsupported_and_empty_sources() {
        assert_eq!(mermaid_to_svg("", true, true, "Arial"), "");
        assert_eq!(mermaid_to_svg("pie title x", true, true, "Arial"), "");
        assert_eq!(mermaid_to_svg("sequenceDiagram\n", true, true, "Arial"), "");
        let svg = mermaid_to_svg("sequenceDiagram\nA->>B: x\nNote over , y: z", false, false, "Arial");
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>") && !svg.contains(">z<"), "{svg}");
    }

    #[test]
    fn labels_and_chains_models_write() {
        let of = |src: &str| {
            let f = parse_flowchart(src);
            (f.labels.clone(), f.edges.iter().map(|e| format!("{}{}{}", f.order[e.0], f.order[e.1], e.2)).collect::<Vec<_>>())
        };
        for (src, labels, edges) in [
            (r#"A["SM[46]"] -->|"waits for"| B["SM[47]<br/>holds it"]"#, &["SM[46]", "SM[47] holds it"][..], &["ABwaits for"][..]),
            ("A[SM[46]] --> B[Core_1]", &["SM[46]", "Core_1"], &["AB"]),
            (r#"A("Low (idle)") --> B{Late?}"#, &["Low (idle)", "Late?"], &["AB"]),
            ("B{Late?} -->|yes| C{{SM[46]}}", &["Late?", "SM[46]"], &["BCyes"]),
            ("A --> B -.-> C ==> D", &["A", "B", "C", "D"], &["AB", "BC", "CD"]),
            ("subgraph one\nA[x]\nend", &["x"], &[]),
        ] {
            let (l, e) = of(&format!("flowchart TD\n{src}"));
            assert_eq!((l.iter().map(String::as_str).collect::<Vec<_>>(), e.iter().map(String::as_str).collect::<Vec<_>>()), (labels.to_vec(), edges.to_vec()), "{src}");
        }
    }

    #[test]
    fn sequence_arrows_without_spaces() {
        let q = parse_sequence("sequenceDiagram\nactor L as SM[46]\nL->>+H: take\nH-->>-L: give\nIdle-x->>H: run\nNote over , H: nobody\n");
        assert_eq!(q.participants.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(), ["SM[46]", "H", "Idle-x"]);
        let rows: Vec<String> = q.rows.iter().map(|r| match r {
            Row::Arrow { src, dst, arrow, msg } => format!("{src} {arrow} {dst} {msg}"),
            Row::Note { who, text } => format!("{who}: {text}"),
        }).collect();
        assert_eq!(rows, ["L ->> H take", "H -->> L give", "Idle-x ->> H run"]);
    }

    /// `id=label …; from>to:label …`
    fn drawn(src: &str) -> String {
        let fc = parse_flowchart(&format!("graph LR\n{src}"));
        let nodes: Vec<String> = fc.order.iter().zip(&fc.labels).map(|(id, l)| format!("{id}={l}")).collect();
        let edges: Vec<String> = fc.edges.iter().map(|(a, b, l)| format!("{}>{}:{l}", fc.order[*a], fc.order[*b])).collect();
        format!("{}; {}", nodes.join(" "), edges.join(" "))
    }

    #[test]
    fn flowchart_shapes_classes_and_groups() {
        for (src, want) in [
            ("A((Start)) --> B[Take lock]\nB --> C[Blocked]", "A=Start B=Take lock C=Blocked; A>B: B>C:"),
            ("A(((Low (idle)))) --> B([SM[46]]) --> C[(Trace)]", "A=Low (idle) B=SM[46] C=Trace; A>B: B>C:"),
            ("A[x] --> B[y]:::hot-red\nB:::hot-->C[z]", "A=x B=y C=z; A>B: B>C:"),
            ("A & B[y] -->|n| C & D", "A=A B=y C=C D=D; A>C:n A>D:n B>C:n B>D:n"),
            ("subgraph S[\"a --> b\"]\nA --> B\nend\nclassDef hot fill:#f00\nclass A hot", "A=A B=B; A>B:"),
        ] {
            assert_eq!(drawn(src), want, "{src}");
        }
    }

    /// The source is shown instead of a diagram without some of its links.
    #[test]
    fn no_diagram_for_links_that_cannot_be_read() {
        for link in ["A@{ shape: cyl } --> B", "A <--> B", "A ---> B", "A --x B"] {
            let src = format!("graph LR\nX[one] --> Y[two]\n{link}");
            assert_eq!(mermaid_to_svg(&src, true, false, "Arial"), "", "{link}");
            assert_eq!(mermaid_hit_regions(&src), [], "{link}");
        }
    }

    #[test]
    fn boxes_to_click() {
        let h = mermaid_hit_regions("graph TD\nA[Low[266]] --> B[late jump:12.5]");
        assert_eq!(h.iter().map(|h| (h.kind, h.value.as_str())).collect::<Vec<_>>(), [("highlight", "Low[266]"), ("jump", "12.5")]);
        assert_eq!(mermaid_hit_regions("sequenceDiagram\nA->>B: x")[1], Hit { x: 166.0, y: 18.0, w: 120.0, h: 28.0, kind: "highlight", value: "B".into() });
        assert_eq!(mermaid_hit_regions("pie\n"), []);
    }

    #[test]
    fn sequence_layout() {
        let svg = mermaid_to_svg("sequenceDiagram\nparticipant L as Low[266]\nL->>M: take", true, false, "Arial");
        assert!(svg.contains("width=\"302\" height=\"132\""), "{svg}");
        assert!(svg.contains("<a href=\"btfhighlight:task/Low%5B266%5D\"><rect x=\"16.0\" y=\"18.0\" width=\"120.0\""), "{svg}");
        assert!(svg.contains("<line x1=\"76.0\" y1=\"76.0\" x2=\"218.0\" y2=\"76.0\""), "{svg}");
    }
}
