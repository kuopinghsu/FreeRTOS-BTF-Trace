//! Compact chord / matrix topology view (`_ChordDiagramWidget(compact=True)`,
//! the Corridor Inspector's "Topology" pane; web `MiniChordPanel.vue`).
//!
//! Circle view: split rings per core (outer = egress / departures, inner =
//! ingress / arrivals), tapered gradient ribbons for every directed core pair
//! (bidirectional pairs bowed apart), stride-thinned labels. Matrix view
//! (forced above 16 cores): source rows × destination columns. Two 22 px
//! toggle buttons sit in the top-right corner.

use crate::theme::{core_color, with_alpha, Tokens, R_MD};
use btf_core::corridor::chord::{self, ChordLayout};
use egui::epaint::{Mesh, TextShape};
use egui::{
    Color32, CursorIcon, FontFamily, FontId, Galley, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use std::f64::consts::PI;

/// What a click on the view asks the inspector to do (Python signals).
#[derive(Clone, Debug, PartialEq)]
pub enum ChordEvent {
    /// `core_clicked({"clear": True})`: click on empty space.
    Clear,
    /// `core_clicked({"core_index", "side"})`: `side` is `egress`/`ingress`.
    Core { index: usize, side: Option<String> },
    /// `pair_clicked(index)`: shift-click on a second core.
    Pair(usize),
    /// `corridor_clicked(from, to)`.
    Corridor(String, String),
    /// `corridor_dbl(from, to)`.
    CorridorDbl(String, String),
}

/// `hover_info` payload (`{type: "core", index, side}` /
/// `{type: "corridor", from, to, count}`) for an inspector footer.
#[derive(Clone, Debug, PartialEq)]
pub enum ChordHover {
    Core {
        index: usize,
        side: String,
    },
    Corridor {
        from: String,
        to: String,
        count: i64,
    },
}

// Compact geometry (`compact=True`; web MiniChordPanel constants).
const OUTER_PAD: f64 = 36.0;
const MIN_RADIUS: f64 = 16.0;
const BIDIR_SEP: f64 = 5.0;
const RIBBON_ALPHA: f32 = 0.72;
const LABEL_GAP: f64 = 12.0;
const MATRIX_PAD_L: f64 = 36.0;
/// Extra top pad so the icon row does not cover cells / rotated labels.
const MATRIX_PAD_T: f64 = 64.0;
const MATRIX_CORE_LIMIT: usize = 16;
/// `_CHORD_GRAD_SOURCE_STOP` (parser.py).
const GRAD_SOURCE_STOP: f64 = 0.7;
/// Quadratic control-point pull toward the centre.
const PULL: f64 = 0.18;
const BTN: f32 = 28.0;
/// Curve samples per ribbon edge (paint + hit outline).
const RIBBON_STEPS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Egress,
    Ingress,
}

impl Side {
    fn as_str(self) -> &'static str {
        match self {
            Side::Egress => "egress",
            Side::Ingress => "ingress",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    All,
    Egress,
    Ingress,
}

fn alpha(c: Color32, a: f64) -> Color32 {
    with_alpha(c, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

type P = (f64, f64);

fn point_at(cx: f64, cy: f64, angle: f64, r: f64) -> P {
    (cx + r * angle.cos(), cy + r * angle.sin())
}

fn quad(p1: P, c: P, p2: P, t: f64) -> P {
    let u = 1.0 - t;
    (
        u * u * p1.0 + 2.0 * u * t * c.0 + t * t * p2.0,
        u * u * p1.1 + 2.0 * u * t * c.1 + t * t * p2.1,
    )
}

/// `_dist_point_to_quad` (16-step sampled distance).
fn dist_point_to_quad(mx: f64, my: f64, p1: P, ctrl: P, p2: P) -> f64 {
    let steps = 16;
    let mut best = 1e18_f64;
    for k in 0..=steps {
        let (x, y) = quad(p1, ctrl, p2, k as f64 / steps as f64);
        best = best.min((mx - x).hypot(my - y));
    }
    best
}

fn dist_point_seg(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// Odd-even point-in-polygon (`QPainterPath` default fill rule).
fn poly_contains(poly: &[P], p: P) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `_tapered_ribbon_path` control points: the filled shape is
/// `sL -quad(cL)-> dL -> dR -quad(cR)-> sR -> close`.
struct Ribbon {
    p1: P,
    p2: P,
    ctrl: P,
    s_l: P,
    s_r: P,
    d_l: P,
    d_r: P,
    c_l: P,
    c_r: P,
}

impl Ribbon {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cx: f64,
        cy: f64,
        r_inner: f64,
        a0: f64,
        a1: f64,
        src_half: f64,
        dst_half: f64,
        bidir_offset: f64,
    ) -> Self {
        let p1 = point_at(cx, cy, a0, r_inner);
        let p2 = point_at(cx, cy, a1, r_inner);
        let (mx, my) = ((p1.0 + p2.0) / 2.0, (p1.1 + p2.1) / 2.0);
        let (vx, vy) = (mx - cx, my - cy);
        let vlen = nz(vx.hypot(vy));
        let (vx, vy) = (vx / vlen, vy / vlen);
        let (perp_x, perp_y) = (-vy, vx);
        let ctrl = (
            cx + vx * r_inner * PULL + perp_x * bidir_offset,
            cy + vy * r_inner * PULL + perp_y * bidir_offset,
        );
        let (t0x, t0y) = (ctrl.0 - p1.0, ctrl.1 - p1.1);
        let t0len = nz(t0x.hypot(t0y));
        let (n0x, n0y) = (-t0y / t0len, t0x / t0len);
        let (t1x, t1y) = (p2.0 - ctrl.0, p2.1 - ctrl.1);
        let t1len = nz(t1x.hypot(t1y));
        let (n1x, n1y) = (-t1y / t1len, t1x / t1len);
        let (mid_nx, mid_ny) = ((n0x + n1x) / 2.0, (n0y + n1y) / 2.0);
        let mid_half = (src_half + dst_half) / 2.0;
        Ribbon {
            p1,
            p2,
            ctrl,
            s_l: (p1.0 + n0x * src_half, p1.1 + n0y * src_half),
            s_r: (p1.0 - n0x * src_half, p1.1 - n0y * src_half),
            d_l: (p2.0 + n1x * dst_half, p2.1 + n1y * dst_half),
            d_r: (p2.0 - n1x * dst_half, p2.1 - n1y * dst_half),
            c_l: (ctrl.0 + mid_nx * mid_half, ctrl.1 + mid_ny * mid_half),
            c_r: (ctrl.0 - mid_nx * mid_half, ctrl.1 - mid_ny * mid_half),
        }
    }

    /// Sampled edges: left `sL→dL`, right `sR→dR` (same parameter per index).
    fn edges(&self) -> (Vec<P>, Vec<P>) {
        let n = RIBBON_STEPS;
        let left = (0..=n)
            .map(|k| quad(self.s_l, self.c_l, self.d_l, k as f64 / n as f64))
            .collect();
        let right = (0..=n)
            .map(|k| quad(self.s_r, self.c_r, self.d_r, k as f64 / n as f64))
            .collect();
        (left, right)
    }

    /// Closed outline polygon (path order).
    fn outline(&self) -> Vec<P> {
        let (left, mut right) = self.edges();
        right.reverse();
        let mut poly = left;
        poly.extend(right);
        poly
    }
}

/// Python's `x or 1.0` for a vector length.
fn nz(v: f64) -> f64 {
    if v == 0.0 {
        1.0
    } else {
        v
    }
}

/// `parser._core_short_name`: `Core_3` → `c3` (other names unchanged).
fn core_short_name(core: &str) -> String {
    match core.strip_prefix("Core_") {
        Some(t) if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) => format!("c{t}"),
        _ => core.to_string(),
    }
}

/// Baseline offset inside a one-line galley plus the font's ascent/descent.
fn text_metrics(g: &Galley) -> (f32, f32, f32) {
    if let Some(row) = g.rows.first() {
        if let Some(gl) = row.row.glyphs.first() {
            let asc = gl.font_ascent;
            return (row.pos.y + gl.pos.y, asc, (gl.font_height - asc).max(0.0));
        }
    }
    let h = g.size().y;
    (h * 0.8, h * 0.8, h * 0.2)
}

/// `_ChordDiagramWidget(compact=True)`.
pub struct ChordView {
    cores: Vec<String>,
    grid: Vec<Vec<i64>>,
    layout: Option<ChordLayout>,
    max_count: i64,
    hover_index: Option<usize>,
    hover_side: Option<Side>,
    hover_corridor: Option<(usize, usize)>,
    hover_info: Option<ChordHover>,
    pinned_hover: bool,
    focus_pair: Option<(usize, usize)>,
    focus_cores: Vec<usize>,
    direction_mode: Dir,
    matrix: bool,
    /// Widget size of the last `show` (hit tests run in local coords).
    size: (f64, f64),
    pointer_inside: bool,
    last_pointer: Option<Pos2>,
}

impl Default for ChordView {
    fn default() -> Self {
        Self {
            cores: vec![],
            grid: vec![],
            layout: None,
            max_count: 0,
            hover_index: None,
            hover_side: None,
            hover_corridor: None,
            hover_info: None,
            pinned_hover: false,
            focus_pair: None,
            focus_cores: vec![],
            direction_mode: Dir::All,
            matrix: false,
            size: (200.0, 200.0),
            pointer_inside: false,
            last_pointer: None,
        }
    }
}

impl ChordView {
    /// `set_data(cores, grid)` (no-op when unchanged).
    pub fn set_data(&mut self, cores: &[String], grid: &[Vec<i64>]) {
        if cores == self.cores.as_slice() && grid == self.grid.as_slice() {
            return;
        }
        self.cores = cores.to_vec();
        self.grid = grid.to_vec();
        let gf: Vec<Vec<f64>> = self
            .grid
            .iter()
            .map(|r| r.iter().map(|&v| v as f64).collect())
            .collect();
        self.layout = Some(chord::build_chord_layout(&self.cores, &gf));
        let n = self.cores.len();
        let mut m = 0;
        for i in 0..n {
            for j in 0..n {
                if i != j {
                    m = m.max(self.count(i, j));
                }
            }
        }
        self.max_count = m;
        if self.hover_index.is_some() || self.hover_corridor.is_some() {
            self.hover_index = None;
            self.hover_side = None;
            self.hover_corridor = None;
            self.hover_info = None;
        }
        self.pinned_hover = false;
        if n > MATRIX_CORE_LIMIT {
            self.matrix = true;
        }
    }

    /// `set_direction_mode("all" | "egress" | "ingress")`.
    pub fn set_direction_mode(&mut self, mode: &str) {
        self.direction_mode = match mode {
            "egress" => Dir::Egress,
            "ingress" => Dir::Ingress,
            _ => Dir::All,
        };
    }

    /// `set_focus_cores(indices)`.
    pub fn set_focus_cores(&mut self, indices: &[usize]) {
        let n = self.cores.len();
        self.focus_cores = indices.iter().copied().filter(|&i| i < n).collect();
    }

    /// `set_focus_pair(from, to)` (None clears).
    pub fn set_focus_pair(&mut self, from: Option<&str>, to: Option<&str>) {
        let idx = |c: Option<&str>| {
            c.filter(|s| !s.is_empty())
                .and_then(|s| self.cores.iter().position(|x| x == s))
        };
        self.focus_pair = match (idx(from), idx(to)) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        };
    }

    /// `set_view_mode("circle" | "matrix")`.
    pub fn set_view_mode(&mut self, mode: &str) {
        self.matrix = mode == "matrix" || self.cores.len() > MATRIX_CORE_LIMIT;
    }

    /// Current view: `"circle"` or `"matrix"`.
    #[allow(dead_code)]
    pub fn view_mode(&self) -> &'static str {
        if self.matrix {
            "matrix"
        } else {
            "circle"
        }
    }

    /// `set_hover_index(index, pinned=)`: programmatically highlight a core
    /// arc (and its chords). A pinned highlight survives the pointer leaving.
    #[allow(dead_code)]
    pub fn set_hover_index(&mut self, index: Option<usize>, pinned: bool) {
        let index = index.filter(|&i| i < self.cores.len());
        self.pinned_hover = pinned && index.is_some();
        if index != self.hover_index {
            self.hover_index = index;
            if index.is_none() {
                self.hover_side = None;
            }
        }
    }

    /// `clear_hover()` (kept while a pinned highlight is active).
    pub fn clear_hover(&mut self) {
        if self.pinned_hover {
            return;
        }
        self.hover_index = None;
        self.hover_side = None;
        self.hover_corridor = None;
        self.hover_info = None;
    }

    /// Last `hover_info` (None when nothing is hovered).
    #[allow(dead_code)]
    pub fn hover_info(&self) -> Option<&ChordHover> {
        self.hover_info.as_ref()
    }

    /// `hover_changed` state: the hovered / highlighted core index.
    #[allow(dead_code)]
    pub fn hover_index(&self) -> Option<usize> {
        self.hover_index
    }

    // ------------------------------------------------------------ helpers

    fn count(&self, i: usize, j: usize) -> i64 {
        self.grid
            .get(i)
            .and_then(|r| r.get(j))
            .copied()
            .unwrap_or(0)
    }

    fn geometry(&self) -> (f64, f64, f64) {
        let (w, h) = self.size;
        let (cx, cy) = (w / 2.0, h / 2.0);
        (cx, cy, MIN_RADIUS.max(w.min(h) / 2.0 - OUTER_PAD))
    }

    /// Side of a matrix cell: all cores fit, there is nothing to scroll.
    fn matrix_cell(&self) -> f64 {
        let n = self.cores.len().max(1) as f64;
        let (w, h) = self.size;
        0.1_f64.max(((w - MATRIX_PAD_L - 8.0) / n).min((h - MATRIX_PAD_T - 8.0) / n))
    }

    fn arc_focused(&self, index: usize) -> bool {
        if let Some((a, b)) = self.focus_pair {
            if index == a || index == b {
                return true;
            }
        }
        self.focus_cores.contains(&index)
    }

    fn is_dim_pair(&self, i: usize, j: usize) -> bool {
        if let Some((fi, tj)) = self.focus_pair {
            return !(i == fi && j == tj);
        }
        let fc = &self.focus_cores;
        if fc.len() == 1 {
            return i != fc[0] && j != fc[0];
        }
        if fc.len() == 2 {
            let (a, b) = (fc[0], fc[1]);
            return !((i == a && j == b) || (i == b && j == a));
        }
        let hovered = self.hover_index;
        match self.hover_side {
            Some(Side::Egress) => hovered.is_some_and(|h| i != h),
            Some(Side::Ingress) => hovered.is_some_and(|h| j != h),
            None => hovered.is_some_and(|h| h != i && h != j),
        }
    }

    /// Direction filter (`egress`/`ingress` show only the focused core's side).
    fn direction_hides(&self, i: usize, j: usize) -> bool {
        match (self.direction_mode, self.focus_cores.first()) {
            (Dir::Egress, Some(&f)) => i != f,
            (Dir::Ingress, Some(&f)) => j != f,
            _ => false,
        }
    }

    /// Cores whose label is always drawn (focus, hover, hovered corridor).
    fn label_extra(&self) -> Vec<usize> {
        let mut extra = self.focus_cores.clone();
        extra.extend(self.hover_index);
        if let Some((a, b)) = self.focus_pair {
            extra.extend([a, b]);
        }
        if let Some((a, b)) = self.hover_corridor {
            extra.extend([a, b]);
        }
        extra
    }

    fn ribbon(
        &self,
        layout: &ChordLayout,
        i: usize,
        j: usize,
        cx: f64,
        cy: f64,
        r_ribbon: f64,
    ) -> Ribbon {
        let max_c = if self.max_count == 0 {
            1.0
        } else {
            self.max_count as f64
        };
        let a0 = layout.egress_tick_angle(i, j);
        let a1 = layout.ingress_tick_angle(j, i);
        let (src_half, dst_half) = layout.ribbon_half_widths(i, j, max_c);
        let bidir = self.count(j, i) > 0;
        let sign = if i < j { 1.0 } else { -1.0 };
        let off = if bidir { BIDIR_SEP * sign } else { 0.0 };
        Ribbon::new(cx, cy, r_ribbon, a0, a1, src_half, dst_half, off)
    }

    // ------------------------------------------------------------ hit tests

    fn hit_matrix_cell(&self, mx: f64, my: f64) -> Option<(usize, usize)> {
        let n = self.cores.len();
        if n == 0 {
            return None;
        }
        let cell = self.matrix_cell();
        let j = ((mx - MATRIX_PAD_L) / cell).floor() as i64;
        let i = ((my - MATRIX_PAD_T) / cell).floor() as i64;
        if i < 0 || j < 0 || i >= n as i64 || j >= n as i64 {
            return None;
        }
        // Cells of a pixel or two are met from next to them as well.
        let reach = if cell >= 4.0 { 0 } else { (2.0 / cell).ceil() as i64 };
        let near = |k: i64| (k - reach).max(0) as usize..((k + reach + 1) as usize).min(n);
        let mut best: Option<(i64, usize, usize)> = None;
        for bi in near(i) {
            for bj in near(j) {
                if bi == bj || self.count(bi, bj) == 0 || self.direction_hides(bi, bj) {
                    continue;
                }
                let d = (bi as i64 - i).pow(2) + (bj as i64 - j).pow(2);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, bi, bj));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    fn hit_arc(&self, mx: f64, my: f64) -> Option<(usize, Side)> {
        if self.matrix {
            return None;
        }
        let layout = self.layout.as_ref().filter(|l| !l.arcs.is_empty())?;
        let (cx, cy, r) = self.geometry();
        let (dx, dy) = (mx - cx, my - cy);
        let side = match chord::hit_ring(dx.hypot(dy), r)? {
            "egress" => Side::Egress,
            _ => Side::Ingress,
        };
        let angle = dy.atan2(dx);
        for arc in &layout.arcs {
            let mut a = angle;
            while a < arc.start_angle {
                a += 2.0 * PI;
            }
            while a > arc.start_angle + 2.0 * PI {
                a -= 2.0 * PI;
            }
            if a <= arc.end_angle {
                return Some((arc.index, side));
            }
        }
        None
    }

    fn hit_corridor(&self, mx: f64, my: f64) -> Option<(usize, usize)> {
        if self.matrix {
            return self.hit_matrix_cell(mx, my);
        }
        let layout = self.layout.as_ref()?;
        if self.cores.is_empty() {
            return None;
        }
        let (cx, cy, r) = self.geometry();
        let (_, _, r_ribbon) = chord::ring_geometry(r);
        let max_c = if self.max_count == 0 {
            1.0
        } else {
            self.max_count as f64
        };
        let n = self.cores.len();
        let pt = (mx, my);
        let mut best = None;
        let mut best_d = 1e18_f64;
        for i in 0..n {
            for j in 0..n {
                if i == j || self.count(i, j) == 0 || self.direction_hides(i, j) {
                    continue;
                }
                let (src_half, dst_half) = layout.ribbon_half_widths(i, j, max_c);
                let rb = self.ribbon(layout, i, j, cx, cy, r_ribbon);
                let score = dist_point_to_quad(mx, my, rb.p1, rb.ctrl, rb.p2);
                let thresh = src_half.max(dst_half).max(4.0) + 8.0;
                let hit = score <= thresh || {
                    let poly = rb.outline();
                    // QPainterPathStroker(width).createStroke(path).contains(pt)
                    let half_w = 10.0_f64.max(src_half + dst_half + 4.0) / 2.0;
                    poly_contains(&poly, pt)
                        || (0..poly.len()).any(|k| {
                            dist_point_seg(pt, poly[k], poly[(k + 1) % poly.len()]) <= half_w
                        })
                };
                if !hit {
                    continue;
                }
                if score < best_d {
                    best_d = score;
                    best = Some((i, j));
                }
            }
        }
        best
    }

    fn corridor_info(&self, i: usize, j: usize) -> ChordHover {
        ChordHover::Corridor {
            from: self.cores[i].clone(),
            to: self.cores[j].clone(),
            count: self.count(i, j),
        }
    }

    /// `_update_hover(mx, my)`.
    fn update_hover(&mut self, mx: f64, my: f64) {
        if self.matrix {
            let Some((i, j)) = self.hit_matrix_cell(mx, my) else {
                self.clear_hover();
                return;
            };
            self.hover_info = Some(self.corridor_info(i, j));
            self.hover_corridor = Some((i, j));
            self.hover_index = Some(i);
            self.hover_side = Some(Side::Egress);
            return;
        }
        if let Some((i, j)) = self.hit_corridor(mx, my) {
            self.hover_info = Some(self.corridor_info(i, j));
            self.hover_corridor = Some((i, j));
            self.hover_index = Some(i);
            self.hover_side = Some(Side::Egress);
            return;
        }
        let Some((found, side)) = self.hit_arc(mx, my) else {
            self.clear_hover();
            return;
        };
        self.hover_corridor = None;
        self.hover_info = Some(ChordHover::Core {
            index: found,
            side: side.as_str().to_string(),
        });
        self.hover_index = Some(found);
        self.hover_side = Some(side);
    }

    /// `mousePressEvent`.
    fn press(&self, mx: f64, my: f64, shift: bool, out: &mut Vec<ChordEvent>) {
        if let Some((i, j)) = self.hit_corridor(mx, my) {
            out.push(ChordEvent::Corridor(
                self.cores[i].clone(),
                self.cores[j].clone(),
            ));
            return;
        }
        match self.hit_arc(mx, my) {
            None => out.push(ChordEvent::Clear),
            Some((index, _)) if shift => out.push(ChordEvent::Pair(index)),
            Some((index, side)) => out.push(ChordEvent::Core {
                index,
                side: Some(side.as_str().to_string()),
            }),
        }
    }

    // ------------------------------------------------------------ show

    /// Paint into `rect` and handle hover / clicks / the circle-matrix
    /// toggle buttons.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        tk: &Tokens,
        colorblind: bool,
    ) -> Vec<ChordEvent> {
        let mut events = vec![];
        self.size = (rect.width() as f64, rect.height() as f64);
        let id = ui.scope_id().with("ci_chord_view");
        let canvas = ui.interact(rect, id, Sense::click());

        // Toggle buttons (registered after the canvas so they sit on top).
        let matrix_r = Rect::from_min_size(
            Pos2::new(rect.right() - 4.0 - BTN, rect.top() + 4.0),
            Vec2::splat(BTN),
        );
        let circle_r = matrix_r.translate(Vec2::new(-(BTN + 4.0), 0.0));
        let circle_enabled = self.cores.len() <= MATRIX_CORE_LIMIT;
        let circle_resp = ui
            .interact(
                circle_r,
                id.with("circle"),
                if circle_enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text("Circular topology");
        let matrix_resp = ui
            .interact(matrix_r, id.with("matrix"), Sense::click())
            .on_hover_text("Core-to-core matrix");
        if circle_enabled && circle_resp.clicked() {
            self.set_view_mode("circle");
        }
        if matrix_resp.clicked() {
            self.set_view_mode("matrix");
        }
        if (circle_enabled && circle_resp.hovered()) || matrix_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        // Hover: mouse moves over the canvas. The buttons are child widgets
        // in Qt: over an enabled one the canvas sees neither moves nor a
        // leave; a disabled one passes its mouse events through (so a click
        // on the disabled circle button is a click on empty canvas).
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let inside = pointer.is_some_and(|p| ui.rect_contains_pointer(rect) && rect.contains(p));
        let on_btn = pointer
            .is_some_and(|p| (circle_enabled && circle_r.contains(p)) || matrix_r.contains(p));
        if inside {
            let p = pointer.unwrap_or_default();
            if !on_btn && self.last_pointer != Some(p) {
                self.update_hover((p.x - rect.left()) as f64, (p.y - rect.top()) as f64);
            }
            self.last_pointer = Some(p);
        } else if self.pointer_inside {
            self.clear_hover();
            self.last_pointer = None;
        }
        self.pointer_inside = inside;

        // Clicks (`mousePressEvent`; a double-click also runs
        // `mouseDoubleClickEvent`, whose super() re-runs the press).
        if canvas.clicked() {
            if let Some(p) = canvas.interact_pointer_pos() {
                let (mx, my) = ((p.x - rect.left()) as f64, (p.y - rect.top()) as f64);
                if canvas.double_clicked() {
                    if let Some((i, j)) = self.hit_corridor(mx, my) {
                        events.push(ChordEvent::CorridorDbl(
                            self.cores[i].clone(),
                            self.cores[j].clone(),
                        ));
                    }
                }
                let shift = ui.input(|i| i.modifiers.shift);
                self.press(mx, my, shift, &mut events);
            }
        }

        let painter = ui.painter_at(rect);
        if !self.cores.is_empty() {
            if self.matrix {
                self.paint_matrix(&painter, rect.min, tk, colorblind);
            } else {
                self.paint_circle(ui, &painter, rect.min, tk, colorblind);
            }
        }

        for (r, checked, enabled, name, icon) in [
            (
                circle_r,
                !self.matrix,
                circle_enabled,
                "ci_chord",
                crate::icons::IC_CHORD,
            ),
            (
                matrix_r,
                self.matrix,
                true,
                "ci_heatmap",
                crate::icons::IC_HEATMAP,
            ),
        ] {
            painter.rect(
                r,
                R_MD,
                if checked { tk.selected } else { tk.mid },
                Stroke::new(1.0, if enabled { tk.control_border } else { tk.sep }),
                StrokeKind::Inside,
            );
            let fg = if !enabled { tk.tb_disabled } else if checked { tk.on_selected } else { tk.icon_tint };
            crate::icons::ic(name, icon, fg, 14.0)
                .paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(15.0)));
        }
        events
    }

    // ------------------------------------------------------------ painting

    fn label_color(tk: &Tokens) -> Color32 {
        tk.fg_dim
    }

    fn paint_matrix(&self, painter: &Painter, o: Pos2, tk: &Tokens, colorblind: bool) {
        let cores = &self.cores;
        let n = cores.len();
        let cell = self.matrix_cell();
        let max_c = if self.max_count == 0 {
            1.0
        } else {
            self.max_count as f64
        };
        let label_color = Self::label_color(tk);
        let font = FontId::new(11.0, FontFamily::Monospace);
        let extra = self.label_extra();
        let step = chord::label_step(n, 14.0, n as f64 * cell);
        let at = |x: f64, y: f64| Pos2::new(o.x + x as f32, o.y + y as f32);
        for (i, core) in cores.iter().enumerate() {
            if !chord::label_visible(i, step, &extra) {
                continue;
            }
            let name = core_short_name(core);
            let g = painter.layout_no_wrap(name, font.clone(), label_color);
            let (base, asc, desc) = text_metrics(&g);
            // Row label: right-aligned + v-centred on its row, which can be
            // lower than the name.
            let mid = MATRIX_PAD_T + (i as f64 + 0.5) * cell;
            let row_r = Rect::from_min_max(at(0.0, mid - 10.0), at(MATRIX_PAD_L - 4.0, mid + 10.0));
            let baseline = row_r.center().y + (asc - desc) / 2.0;
            let pos = Pos2::new(row_r.right() - g.size().x, baseline - base);
            painter
                .with_clip_rect(row_r.intersect(painter.clip_rect()))
                .galley(pos, g.clone(), label_color);
            // Column label: baseline-left at (x, pad_t - 4), rotated -45°.
            let origin = at(
                MATRIX_PAD_L + i as f64 * cell + cell / 2.0,
                MATRIX_PAD_T - 4.0,
            );
            let ang = -std::f32::consts::FRAC_PI_4;
            let off = egui::emath::Rot2::from_angle(ang) * Vec2::new(0.0, base);
            painter.add(TextShape::new(origin - off, g, label_color).with_angle(ang));
        }
        let empty = with_alpha(tk.fg, 16);
        let (w, h) = self.size;
        for (i, core) in cores.iter().enumerate() {
            if MATRIX_PAD_T + i as f64 * cell > h {
                break; // clipped away
            }
            let row_col = core_color(core, tk.dark, colorblind);
            for j in 0..n {
                if MATRIX_PAD_L + j as f64 * cell > w {
                    break;
                }
                let mut v = if i == j { 0 } else { self.count(i, j) };
                if self.direction_hides(i, j) {
                    v = 0;
                }
                let (x, y) = (
                    MATRIX_PAD_L + j as f64 * cell,
                    MATRIX_PAD_T + i as f64 * cell,
                );
                let side = cell - (cell / 4.0).min(1.0);
                let mut r = Rect::from_min_max(at(x, y), at(x + side, y + side));
                if v == 0 {
                    painter.rect_filled(r, 0.0, empty);
                } else {
                    if cell < 4.0 {
                        // Still to be seen among 128 cores.
                        r = Rect::from_center_size(at(x + cell / 2.0, y + cell / 2.0), Vec2::splat(3.0));
                    }
                    let base = if self.is_dim_pair(i, j) { 0.08 } else { 0.9 };
                    painter.rect_filled(
                        r,
                        0.0,
                        alpha(row_col, base * (0.25 + 0.75 * (v as f64 / max_c)).min(1.0)),
                    );
                }
            }
        }
    }

    fn paint_circle(
        &self,
        ui: &egui::Ui,
        painter: &Painter,
        o: Pos2,
        tk: &Tokens,
        colorblind: bool,
    ) {
        let Some(layout) = self.layout.as_ref().filter(|l| !l.arcs.is_empty()) else {
            return;
        };
        let cores = &self.cores;
        let n = cores.len();
        let (cx, cy, r) = self.geometry();
        let (r_egress, r_ingress, r_ribbon) = chord::ring_geometry(r);
        let feather = 1.0 / ui.ctx().pixels_per_point();
        let at = |p: P| Pos2::new(o.x + p.0 as f32, o.y + p.1 as f32);
        let color = |c: &str| core_color(c, tk.dark, colorblind);

        for i in 0..n {
            for j in 0..n {
                if i == j || self.count(i, j) == 0 || self.direction_hides(i, j) {
                    continue;
                }
                let rb = self.ribbon(layout, i, j, cx, cy, r_ribbon);
                let op = if self.is_dim_pair(i, j) {
                    0.05
                } else if self.hover_corridor == Some((i, j)) {
                    0.95
                } else {
                    RIBBON_ALPHA
                };
                paint_ribbon(
                    painter,
                    o,
                    &rb,
                    color(&cores[i]),
                    color(&cores[j]),
                    op,
                    feather,
                );
            }
        }

        let label_color = Self::label_color(tk);
        let size = (12.0 * crate::fonts::px(ui) / crate::app::UI_FONT_PX).round().clamp(11.0, 15.0);
        let normal_font = FontId::new(size, FontFamily::Monospace);
        let bold_font = crate::fonts::mono_bold(size - 1.0);
        let extra = self.label_extra();
        let circ = 2.0 * PI * r.max(1.0);
        let step = chord::label_step(n, 16.0, circ);
        let hovered = self.hover_index;
        let any_focus =
            hovered.is_some() || self.focus_pair.is_some() || !self.focus_cores.is_empty();
        for arc in &layout.arcs {
            let is_hover = hovered == Some(arc.index);
            let focused = is_hover || self.arc_focused(arc.index);
            let dim_arc = any_focus && !focused;
            let col = color(&arc.core);
            let out_op = if dim_arc {
                0.25
            } else if is_hover && self.hover_side == Some(Side::Ingress) {
                0.35
            } else {
                1.0
            };
            stroke_arc(
                painter,
                o,
                cx,
                cy,
                r_egress,
                arc.start_angle,
                arc.end_angle,
                chord::ARC_OUTER as f32,
                alpha(col, out_op),
            );
            let in_op = if dim_arc {
                0.25
            } else if is_hover && self.hover_side == Some(Side::Egress) {
                0.35
            } else {
                0.85
            };
            stroke_arc(
                painter,
                o,
                cx,
                cy,
                r_ingress,
                arc.start_angle,
                arc.end_angle,
                chord::ARC_INNER as f32,
                alpha(col, in_op),
            );

            if !chord::label_visible(arc.index, step, &extra) {
                continue;
            }
            let mid = (arc.start_angle + arc.end_angle) / 2.0;
            let lp = at(point_at(
                cx,
                cy,
                mid,
                r_egress + chord::ARC_OUTER / 2.0 + LABEL_GAP,
            ));
            let g = painter.layout_no_wrap(
                core_short_name(&arc.core),
                if focused {
                    bold_font.clone()
                } else {
                    normal_font.clone()
                },
                label_color,
            );
            let (base, asc, desc) = text_metrics(&g);
            let text_w = g.size().x;
            let cos_mid = mid.cos();
            let tx = if cos_mid > 0.15 {
                lp.x
            } else if cos_mid < -0.15 {
                lp.x - text_w
            } else {
                lp.x - text_w / 2.0
            };
            let baseline = lp.y + (asc - desc) / 2.0;
            let pos = Pos2::new(tx, baseline - base);
            painter.galley(pos, g, label_color);
        }
    }
}

/// `_stroke_arc`: flat-capped circular arc (0 = east, + clockwise, y-down).
#[allow(clippy::too_many_arguments)]
fn stroke_arc(
    painter: &Painter,
    o: Pos2,
    cx: f64,
    cy: f64,
    r: f64,
    a0: f64,
    a1: f64,
    width: f32,
    color: Color32,
) {
    let span = a1 - a0;
    if span.abs() < 1e-9 || r <= 0.0 {
        return;
    }
    let segs = ((span.abs() * r / 2.0).ceil() as usize).clamp(2, 512);
    let pts: Vec<Pos2> = (0..=segs)
        .map(|k| {
            let (x, y) = point_at(cx, cy, a0 + span * k as f64 / segs as f64, r);
            Pos2::new(o.x + x as f32, o.y + y as f32)
        })
        .collect();
    painter.add(Shape::line(pts, Stroke::new(width, color)));
}

/// Fill a tapered ribbon with the `QLinearGradient(p1, p2)` (src → 0.7 src →
/// dst) at opacity `op`, as a triangle strip with a feathered outer edge.
fn paint_ribbon(
    painter: &Painter,
    o: Pos2,
    rb: &Ribbon,
    c_src: Color32,
    c_dst: Color32,
    op: f32,
    feather: f32,
) {
    let (left, right) = rb.edges();
    let at = |p: P| Pos2::new(o.x + p.0 as f32, o.y + p.1 as f32);
    let (gx, gy) = (rb.p2.0 - rb.p1.0, rb.p2.1 - rb.p1.1);
    let gl2 = gx * gx + gy * gy;
    let a = (op.clamp(0.0, 1.0) * 255.0).round() as u8;
    let grad = |p: P| -> Color32 {
        let t = if gl2 > 0.0 {
            (((p.0 - rb.p1.0) * gx + (p.1 - rb.p1.1) * gy) / gl2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let c = if t <= GRAD_SOURCE_STOP {
            c_src
        } else {
            let f = ((t - GRAD_SOURCE_STOP) / (1.0 - GRAD_SOURCE_STOP)) as f32;
            let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
            Color32::from_rgb(
                l(c_src.r(), c_dst.r()),
                l(c_src.g(), c_dst.g()),
                l(c_src.b(), c_dst.b()),
            )
        };
        with_alpha(c, a)
    };
    let mut mesh = Mesh::default();
    let n = left.len();
    for k in 0..n {
        let (l, r) = (at(left[k]), at(right[k]));
        let d = (l - r).normalized() * feather;
        mesh.colored_vertex(l, grad(left[k]));
        mesh.colored_vertex(r, grad(right[k]));
        mesh.colored_vertex(l + d, Color32::TRANSPARENT);
        mesh.colored_vertex(r - d, Color32::TRANSPARENT);
    }
    for k in 0..n.saturating_sub(1) {
        let (a, b) = (4 * k as u32, 4 * (k + 1) as u32);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
        mesh.add_triangle(a, a + 2, b);
        mesh.add_triangle(a + 2, b + 2, b);
        mesh.add_triangle(a + 1, a + 3, b + 1);
        mesh.add_triangle(a + 3, b + 3, b + 1);
    }
    // Feather the two end caps along the curve direction.
    if n >= 2 {
        for (k, k2) in [(0usize, 1usize), (n - 1, n - 2)] {
            let mid = |q: usize| {
                at((
                    (left[q].0 + right[q].0) / 2.0,
                    (left[q].1 + right[q].1) / 2.0,
                ))
            };
            let t = (mid(k) - mid(k2)).normalized() * feather;
            let base = mesh.vertices.len() as u32;
            let (l, r) = (4 * k as u32, 4 * k as u32 + 1);
            let (lp, rp) = (mesh.vertices[l as usize].pos, mesh.vertices[r as usize].pos);
            mesh.colored_vertex(lp + t, Color32::TRANSPARENT);
            mesh.colored_vertex(rp + t, Color32::TRANSPARENT);
            mesh.add_triangle(l, r, base);
            mesh.add_triangle(r, base + 1, base);
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(n: usize) -> ChordView {
        let cores: Vec<String> = (0..n).map(|i| format!("Core_{i}")).collect();
        let grid: Vec<Vec<i64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        if i == j {
                            0
                        } else {
                            ((i * 7 + j * 3) % 5) as i64
                        }
                    })
                    .collect()
            })
            .collect();
        let mut v = ChordView::default();
        v.set_data(&cores, &grid);
        v.size = (210.0, 300.0);
        v
    }

    #[test]
    fn matrix_forced_above_16() {
        let mut v = view(17);
        assert_eq!(v.view_mode(), "matrix");
        v.set_view_mode("circle");
        assert_eq!(v.view_mode(), "matrix");
        let mut v = view(4);
        assert_eq!(v.view_mode(), "circle");
        v.set_view_mode("matrix");
        assert_eq!(v.view_mode(), "matrix");
    }

    #[test]
    fn matrix_of_128_cores_fits_the_pane() {
        let n = 128;
        let cores: Vec<String> = (0..n).map(|i| format!("Core_{i}")).collect();
        let mut grid = vec![vec![0i64; n]; n];
        grid[0][n - 1] = 7;
        grid[n - 1][0] = 7;
        let mut v = ChordView::default();
        v.set_data(&cores, &grid);
        v.size = (305.0, 418.0);
        let (cell, last) = (v.matrix_cell(), n as f64 - 0.5);
        assert!(MATRIX_PAD_L + n as f64 * cell <= 305.0 && MATRIX_PAD_T + n as f64 * cell <= 418.0);
        let hit = |x: f64, y: f64| v.hit_corridor(MATRIX_PAD_L + x, MATRIX_PAD_T + y);
        assert_eq!(hit(last * cell, 0.5 * cell), Some((0, n - 1)));
        assert_eq!(hit(-0.5 * cell, last * cell), None);
        // One pixel beside the tiny cell is near enough, the middle is not.
        assert_eq!(hit(0.5 * cell + 1.0, last * cell), Some((n - 1, 0)));
        assert_eq!(hit(40.0 * cell, 60.0 * cell), None);
    }

    #[test]
    fn hidden_directions_cannot_be_clicked() {
        let cores: Vec<String> = (0..4).map(|i| format!("Core_{i}")).collect();
        let grid: Vec<Vec<i64>> = (0..4).map(|i| (0..4).map(|j| if i == j { 0 } else { 5 }).collect()).collect();
        let mut v = ChordView::default();
        v.set_data(&cores, &grid);
        v.size = (400.0, 400.0);
        v.focus_cores = vec![0];
        for view in ["circle", "matrix"] {
            v.set_view_mode(view);
            let mut hits = |dir: Dir| -> Vec<(usize, usize)> {
                v.direction_mode = dir;
                let points = (20..390).step_by(10).flat_map(|x| (70..390).step_by(10).map(move |y| (x as f64, y as f64)));
                points.filter_map(|(x, y)| v.hit_corridor(x, y)).collect()
            };
            assert!(hits(Dir::All).iter().any(|h| h.0 != 0 && h.1 != 0), "{view}");
            let out = hits(Dir::Egress);
            assert!(!out.is_empty() && out.iter().all(|h| h.0 == 0), "{view}: {out:?}");
            let into = hits(Dir::Ingress);
            assert!(!into.is_empty() && into.iter().all(|h| h.1 == 0), "{view}: {into:?}");
        }
    }

    #[test]
    fn dim_rules() {
        let mut v = view(4);
        v.set_focus_pair(Some("Core_0"), Some("Core_1"));
        assert!(!v.is_dim_pair(0, 1));
        assert!(v.is_dim_pair(1, 0));
        v.set_focus_pair(None, None);
        v.set_focus_cores(&[2]);
        assert!(!v.is_dim_pair(2, 3) && !v.is_dim_pair(3, 2) && v.is_dim_pair(0, 1));
        v.set_focus_cores(&[0, 1]);
        assert!(!v.is_dim_pair(1, 0) && v.is_dim_pair(0, 2));
        v.set_focus_cores(&[]);
        v.hover_index = Some(1);
        v.hover_side = Some(Side::Ingress);
        assert!(!v.is_dim_pair(3, 1) && v.is_dim_pair(1, 3));
    }

    #[test]
    fn clicks() {
        let v = view(4);
        let mut ev = vec![];
        v.press(2.0, 2.0, false, &mut ev);
        assert_eq!(ev, vec![ChordEvent::Clear]);
        // Outer ring, straight up from the centre (start of Core_0's arc).
        let (cx, cy, r) = v.geometry();
        let a = v.layout.as_ref().unwrap().arcs[0].clone();
        let mid = (a.start_angle + a.end_angle) / 2.0;
        let (x, y) = point_at(cx, cy, mid, r);
        ev.clear();
        v.press(x, y, false, &mut ev);
        assert_eq!(
            ev,
            vec![ChordEvent::Core {
                index: 0,
                side: Some("egress".into())
            }]
        );
        ev.clear();
        v.press(x, y, true, &mut ev);
        assert_eq!(ev, vec![ChordEvent::Pair(0)]);
    }
}
