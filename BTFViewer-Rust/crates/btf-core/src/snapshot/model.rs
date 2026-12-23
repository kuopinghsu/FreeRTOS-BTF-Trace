//! Shapes, tools and geometry of the Snapshot Editor (`stats.py`
//! `SnapshotEditorDialog` / `_AnnotationCanvas` and the module helpers
//! `_point_to_seg_dist`, `_snap_line_end`, `_constrain_box`).

use super::pymath::{hypot, round_int};
use std::f64::consts::PI;

/// A shape's `type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Arrow,
    DblArrow,
    Line,
    Dash,
    Rect,
    Circle,
    Text,
    Highlight,
    Badge,
    Blur,
    Crop,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Arrow => "arrow",
            Kind::DblArrow => "dblarrow",
            Kind::Line => "line",
            Kind::Dash => "dash",
            Kind::Rect => "rect",
            Kind::Circle => "circle",
            Kind::Text => "text",
            Kind::Highlight => "highlight",
            Kind::Badge => "badge",
            Kind::Blur => "blur",
            Kind::Crop => "crop",
        }
    }

    pub fn from_name(s: &str) -> Option<Kind> {
        Some(match s {
            "arrow" => Kind::Arrow,
            "dblarrow" => Kind::DblArrow,
            "line" => Kind::Line,
            "dash" => Kind::Dash,
            "rect" => Kind::Rect,
            "circle" => Kind::Circle,
            "text" => Kind::Text,
            "highlight" => Kind::Highlight,
            "badge" => Kind::Badge,
            "blur" => Kind::Blur,
            "crop" => Kind::Crop,
            _ => return None,
        })
    }

    /// `_LINE_TOOLS`
    pub fn is_line(self) -> bool {
        matches!(self, Kind::Arrow | Kind::DblArrow | Kind::Line | Kind::Dash | Kind::Highlight)
    }

    /// `_BOX_TOOLS`
    pub fn is_box(self) -> bool {
        matches!(self, Kind::Rect | Kind::Circle | Kind::Blur)
    }

    /// `_STROKE_TYPES`
    pub fn is_stroke(self) -> bool {
        matches!(
            self,
            Kind::Rect | Kind::Circle | Kind::Line | Kind::Arrow | Kind::DblArrow | Kind::Dash | Kind::Highlight
        )
    }

    /// `_DASHABLE`
    pub fn is_dashable(self) -> bool {
        matches!(self, Kind::Rect | Kind::Circle | Kind::Line | Kind::Arrow | Kind::DblArrow | Kind::Dash)
    }

    /// `_NO_OUTLINE`
    pub fn no_outline(self) -> bool {
        matches!(self, Kind::Highlight | Kind::Badge | Kind::Blur | Kind::Crop)
    }

    /// `_SHAPE_LABELS.get(t, 'Shape')`
    pub fn label(self) -> &'static str {
        match self {
            Kind::Arrow => "Arrow",
            Kind::DblArrow => "Double arrow",
            Kind::Line | Kind::Dash => "Line",
            Kind::Rect => "Rectangle",
            Kind::Circle => "Ellipse",
            Kind::Text => "Text",
            Kind::Highlight => "Highlighter",
            Kind::Badge => "Number",
            Kind::Blur => "Blur",
            Kind::Crop => "Shape",
        }
    }
}

/// The rail tools (`_TOOLS`, in rail order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Arrow,
    DblArrow,
    Line,
    Rect,
    Circle,
    Text,
    Highlight,
    Badge,
    Blur,
    Crop,
}

pub const TOOLS: [Tool; 11] = [
    Tool::Select,
    Tool::Arrow,
    Tool::DblArrow,
    Tool::Line,
    Tool::Rect,
    Tool::Circle,
    Tool::Text,
    Tool::Highlight,
    Tool::Badge,
    Tool::Blur,
    Tool::Crop,
];

/// `_RAIL_SEPS`: a separator before these rail indices.
pub const RAIL_SEPS: [usize; 1] = [1];

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "select",
            Tool::Arrow => "arrow",
            Tool::DblArrow => "dblarrow",
            Tool::Line => "line",
            Tool::Rect => "rect",
            Tool::Circle => "circle",
            Tool::Text => "text",
            Tool::Highlight => "highlight",
            Tool::Badge => "badge",
            Tool::Blur => "blur",
            Tool::Crop => "crop",
        }
    }

    pub fn from_name(s: &str) -> Option<Tool> {
        TOOLS.iter().copied().find(|t| t.name() == s)
    }

    /// `_TOOL_LABELS` (the rail tooltips).
    pub fn tooltip(self) -> &'static str {
        match self {
            Tool::Select => "Select / move  (V)",
            Tool::Arrow => "Arrow  (A)",
            Tool::DblArrow => "Double Arrow  (D)",
            Tool::Line => "Line  (L)",
            Tool::Rect => "Rectangle — Shift: square  (R)",
            Tool::Circle => "Circle / Ellipse — Shift: circle  (O)",
            Tool::Text => "Add Text — click to place  (T)",
            Tool::Highlight => "Highlighter  (H)",
            Tool::Badge => "Numbered step badge — click to place  (S)",
            Tool::Blur => "Blur / redact — drag a region  (B)",
            Tool::Crop => "Crop — drag to trim the export  (C)",
        }
    }

    /// `_TOOL_KEYS`
    pub fn for_key(c: char) -> Option<Tool> {
        Some(match c.to_ascii_uppercase() {
            'V' => Tool::Select,
            'A' => Tool::Arrow,
            'D' => Tool::DblArrow,
            'L' => Tool::Line,
            'R' => Tool::Rect,
            'O' => Tool::Circle,
            'T' => Tool::Text,
            'H' => Tool::Highlight,
            'S' => Tool::Badge,
            'B' => Tool::Blur,
            'C' => Tool::Crop,
            _ => return None,
        })
    }

    /// The shape type a drag with this tool draws.
    pub fn kind(self) -> Option<Kind> {
        Some(match self {
            Tool::Select => return None,
            Tool::Arrow => Kind::Arrow,
            Tool::DblArrow => Kind::DblArrow,
            Tool::Line => Kind::Line,
            Tool::Rect => Kind::Rect,
            Tool::Circle => Kind::Circle,
            Tool::Text => Kind::Text,
            Tool::Highlight => Kind::Highlight,
            Tool::Badge => Kind::Badge,
            Tool::Blur => Kind::Blur,
            Tool::Crop => Kind::Crop,
        })
    }
}

/// `_SHORTCUTS` (the `?` panel).
pub const SHORTCUTS: [(&str, &str); 20] = [
    ("V", "Select / move"),
    ("A / D", "Arrow / double arrow"),
    ("L", "Line"),
    ("R / O", "Rectangle / ellipse"),
    ("T", "Text"),
    ("H", "Highlighter"),
    ("S", "Numbered badge"),
    ("B", "Blur / redact"),
    ("C", "Crop"),
    ("1 - 9, 0", "Set stroke width"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+D", "Duplicate selection"),
    ("Delete", "Delete selection / crop"),
    ("Arrows", "Nudge selection (Shift = x10)"),
    ("[ / ]", "Send back / bring forward"),
    ("Ctrl+wheel", "Zoom to cursor"),
    ("Space + drag", "Pan"),
    ("Esc", "Deselect, back to Select"),
    ("?", "This panel"),
];

/// `config._SNAP_PRESET_COLORS`
pub const PRESET_COLORS: [&str; 20] = [
    "#ff4444", "#ff8800", "#ffdd00", "#44cc44", "#00bbff", "#4466ff", "#9944ff", "#ff44aa", "#ffffff",
    "#cccccc", "#888888", "#444444", "#000000", "#cc0000", "#cc5500", "#aa9900", "#007700", "#005588",
    "#002299", "#550099",
];

/// Straight (not premultiplied) RGBA, like a `QColor`.
pub type Rgba = [u8; 4];

/// `QColor(name)` for `#rgb` / `#rrggbb` / `#aarrggbb`.
pub fn parse_color(s: &str) -> Option<Rgba> {
    let h = s.trim().strip_prefix('#')?;
    let v = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
    match h.len() {
        3 => {
            let d = |i| v(i, 1).map(|x| x * 17);
            Some([d(0)?, d(1)?, d(2)?, 255])
        }
        6 => Some([v(0, 2)?, v(2, 2)?, v(4, 2)?, 255]),
        8 => Some([v(2, 2)?, v(4, 2)?, v(6, 2)?, v(0, 2)?]),
        _ => None,
    }
}

/// `QColor.name()`: `#rrggbb`, lower case.
pub fn color_name(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// `QColor.name(QColor.HexArgb)`.
pub fn color_name_argb(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}{:02x}", c[3], c[0], c[1], c[2])
}

/// One annotation: the Python shape dict. Which keys a dict carries depends
/// on how it was made, so optional keys are `Option`s and the coordinate
/// groups carry presence flags (only the parity dumps look at them).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub color: Option<Rgba>,
    pub width: Option<i64>,
    pub dashed: Option<bool>,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub has_line: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub has_wh: bool,
    pub strength: Option<i64>,
    pub n: Option<i64>,
    pub r: Option<f64>,
    pub text: Option<String>,
    pub font_size: Option<i64>,
    pub label: Option<String>,
    pub label_font_size: Option<i64>,
    pub opacity: Option<f64>,
}

impl Shape {
    fn blank(kind: Kind) -> Shape {
        Shape {
            kind,
            color: None,
            width: None,
            dashed: None,
            x1: 0.0,
            y1: 0.0,
            x2: 0.0,
            y2: 0.0,
            has_line: false,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            has_wh: false,
            strength: None,
            n: None,
            r: None,
            text: None,
            font_size: None,
            label: None,
            label_font_size: None,
            opacity: None,
        }
    }

    /// The drag preview `mousePressEvent` starts for a line / box tool.
    pub fn drawing(kind: Kind, color: Rgba, width: i64, dashed: bool, x: f64, y: f64) -> Shape {
        let mut s = Shape::blank(kind);
        s.color = Some(color);
        s.width = Some(width);
        s.dashed = Some(dashed);
        s.x1 = x;
        s.y1 = y;
        s.x2 = x;
        s.y2 = y;
        s.has_line = true;
        s.x = x;
        s.y = y;
        s.has_wh = true;
        s
    }

    /// The crop drag preview (no colour or width).
    pub fn crop_drawing(x: f64, y: f64) -> Shape {
        let mut s = Shape::blank(Kind::Crop);
        s.x1 = x;
        s.y1 = y;
        s.x2 = x;
        s.y2 = y;
        s.has_line = true;
        s.x = x;
        s.y = y;
        s.has_wh = true;
        s
    }

    pub fn badge(color: Rgba, x: f64, y: f64, n: i64) -> Shape {
        let mut s = Shape::blank(Kind::Badge);
        s.color = Some(color);
        s.x = x;
        s.y = y;
        s.n = Some(n);
        s.r = Some(15.0);
        s
    }

    pub fn text_shape(color: Rgba, font_size: i64, x: f64, y: f64, text: String) -> Shape {
        let mut s = Shape::blank(Kind::Text);
        s.color = Some(color);
        s.font_size = Some(font_size);
        s.x = x;
        s.y = y;
        s.text = Some(text);
        s
    }

    /// `shape.get('color', QColor('#ffffff'))`
    pub fn color_or_white(&self) -> Rgba {
        self.color.unwrap_or([255, 255, 255, 255])
    }

    /// `shape.get('width', 2)`
    pub fn width_or(&self, d: i64) -> i64 {
        self.width.unwrap_or(d)
    }

    pub fn r_or_15(&self) -> f64 {
        self.r.unwrap_or(15.0)
    }

    /// `_shape_is_dashed`
    pub fn is_dashed(&self) -> bool {
        self.dashed.unwrap_or(false) || self.kind == Kind::Dash
    }

    /// The label as Python sees it: `shape.get('label')` truthiness.
    pub fn label_str(&self) -> Option<&str> {
        self.label.as_deref().filter(|s| !s.is_empty())
    }
}

// ------------------------------------------------------------ geometry

/// `_point_to_seg_dist`
pub fn point_to_seg_dist(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let length_sq = dx * dx + dy * dy;
    if length_sq < 1e-6 {
        return hypot(px - x1, py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / length_sq).clamp(0.0, 1.0);
    hypot(px - (x1 + t * dx), py - (y1 + t * dy))
}

fn snap_angles() -> [f64; 8] {
    let deg = [0.0, 45.0, 90.0, 135.0, 180.0, -135.0, -90.0, -45.0];
    deg.map(|a: f64| a * PI / 180.0)
}

/// `_snap_line_end`: snap (x2, y2) to the nearest 45° axis; always with
/// `force` (Shift), else only within 2°.
pub fn snap_line_end(x1: f64, y1: f64, x2: f64, y2: f64, force: bool) -> (f64, f64) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let dist = hypot(dx, dy);
    if dist < 2.0 {
        return (x2, y2);
    }
    let angle = dy.atan2(dx);
    let mut best: Option<f64> = None;
    let mut best_diff = if force { f64::INFINITY } else { 2.0 * PI / 180.0 };
    for snap in snap_angles() {
        let mut diff = angle - snap;
        if diff > PI {
            diff -= 2.0 * PI;
        }
        if diff < -PI {
            diff += 2.0 * PI;
        }
        let abs_diff = diff.abs();
        if abs_diff < best_diff {
            best_diff = abs_diff;
            best = Some(snap);
        }
    }
    match best {
        Some(b) => (x1 + dist * b.cos(), y1 + dist * b.sin()),
        None => (x2, y2),
    }
}

/// `_constrain_box` → (x, y, w, h)
pub fn constrain_box(x1: f64, y1: f64, x2: f64, y2: f64) -> (f64, f64, f64, f64) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let size = dx.abs().min(dy.abs());
    (x1 + if dx < 0.0 { -size } else { 0.0 }, y1 + if dy < 0.0 { -size } else { 0.0 }, size, size)
}

/// A selection handle id (`'start'`, `'end'`, `'nw'` … `'w'`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
}

impl Handle {
    pub fn name(self) -> &'static str {
        match self {
            Handle::Start => "start",
            Handle::End => "end",
            Handle::NW => "nw",
            Handle::N => "n",
            Handle::NE => "ne",
            Handle::E => "e",
            Handle::SE => "se",
            Handle::S => "s",
            Handle::SW => "sw",
            Handle::W => "w",
        }
    }
}

/// `_get_control_points`
pub fn control_points(s: &Shape) -> Vec<(Handle, f64, f64)> {
    if s.kind.is_line() {
        return vec![(Handle::Start, s.x1, s.y1), (Handle::End, s.x2, s.y2)];
    }
    if s.kind.is_box() {
        let (x, y, w, h) = (s.x, s.y, s.w, s.h);
        return vec![
            (Handle::NW, x, y),
            (Handle::N, x + w / 2.0, y),
            (Handle::NE, x + w, y),
            (Handle::E, x + w, y + h / 2.0),
            (Handle::SE, x + w, y + h),
            (Handle::S, x + w / 2.0, y + h),
            (Handle::SW, x, y + h),
            (Handle::W, x, y + h / 2.0),
        ];
    }
    Vec::new()
}

/// `_get_handle_anchor`
pub fn handle_anchor(s: &Shape, h: Handle) -> Option<(f64, f64)> {
    if !s.kind.is_box() {
        return None;
    }
    let (x, y, w, hh) = (s.x, s.y, s.w, s.h);
    match h {
        Handle::NW => Some((x + w, y + hh)),
        Handle::NE => Some((x, y + hh)),
        Handle::SE => Some((x, y)),
        Handle::SW => Some((x + w, y)),
        _ => None,
    }
}

/// `_shape_bounds` → (x, y, w, h)
pub fn shape_bounds(s: &Shape) -> (f64, f64, f64, f64) {
    if s.kind.is_box() {
        return (s.x, s.y, s.w, s.h);
    }
    match s.kind {
        Kind::Badge => {
            let r = s.r_or_15();
            (s.x - r, s.y - r, 2.0 * r, 2.0 * r)
        }
        Kind::Text => {
            let fs = s.font_size.unwrap_or(20) as f64;
            let w = py_len(s.text.as_deref().unwrap_or("")) as f64 * fs * 0.65;
            (s.x, s.y, w, fs)
        }
        _ => {
            let x1 = s.x1.min(s.x2);
            let y1 = s.y1.min(s.y2);
            (x1, y1, (s.x2 - s.x1).abs(), (s.y2 - s.y1).abs())
        }
    }
}

/// Python `len(str)`: code points.
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// `_label_angle_for_line`
pub fn label_angle_for_line(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let mut angle = (y2 - y1).atan2(x2 - x1);
    if angle > PI / 2.0 {
        angle -= PI;
    } else if angle < -PI / 2.0 {
        angle += PI;
    }
    angle
}

/// `_line_label_gap_half`
pub fn line_label_gap_half(s: &Shape, default_font: i64) -> f64 {
    let Some(label) = s.label_str() else {
        return 0.0;
    };
    let fs = s.label_font_size.unwrap_or(default_font) as f64;
    (py_len(label) as f64 * fs * 0.65).max(fs) / 2.0 + 6.0
}

/// `_inspector_dims`
pub fn inspector_dims(s: &Shape) -> String {
    match s.kind {
        Kind::Text => return format!("{} pt", s.font_size.unwrap_or(20)),
        Kind::Badge => return format!("#{}", s.n.unwrap_or(1)),
        _ => {}
    }
    let (_, _, w, h) = shape_bounds(s);
    if s.kind.is_line() {
        return format!("{} px", round_int(hypot(w, h)));
    }
    format!("{} × {}", round_int(w), round_int(h))
}

/// `_size_text`: "1,184 × 759 px"
pub fn size_text(w: f64, h: f64) -> String {
    let grouped = |v: f64| {
        let digits = round_int(v).to_string();
        let mut out = String::new();
        for (i, d) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(d);
        }
        out
    };
    format!("{} × {} px", grouped(w), grouped(h))
}

/// `_shape_label_anchor` → (x, y, angle, font_size, colour)
pub fn shape_label_anchor(s: &Shape, font_size: i64) -> (f64, f64, f64, i64, Rgba) {
    let fs = s.label_font_size.unwrap_or(font_size);
    let col = s.color_or_white();
    if s.kind.is_line() {
        return (
            (s.x1 + s.x2) / 2.0,
            (s.y1 + s.y2) / 2.0,
            label_angle_for_line(s.x1, s.y1, s.x2, s.y2),
            fs,
            col,
        );
    }
    if matches!(s.kind, Kind::Rect | Kind::Circle) {
        return (s.x + s.w / 2.0, s.y + s.h / 2.0, 0.0, fs, col);
    }
    (0.0, 0.0, 0.0, fs, col)
}
