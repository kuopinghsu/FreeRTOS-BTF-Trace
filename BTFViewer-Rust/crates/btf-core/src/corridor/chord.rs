//! Chord diagram layout (`ChordArc`, `ChordLayout`, `_build_chord_layout`,
//! `_chord_ring_geometry`, `_chord_hit_ring`, `_chord_label_*`).

use crate::stats::common::py_fsum;
use std::f64::consts::PI;

/// `ChordArc`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChordArc {
    pub core: String,
    pub index: usize,
    pub start_angle: f64,
    pub end_angle: f64,
    pub total: f64,
    pub out_total: f64,
    pub in_total: f64,
}

/// `ChordLayout`: `tick_angles[i]` maps `j → angle` (insertion order kept;
/// `build_chord_layout` inserts in ascending `j`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChordLayout {
    pub arcs: Vec<ChordArc>,
    pub tick_angles: Vec<Vec<(usize, f64)>>,
    pub egress_ticks: Vec<Vec<(usize, f64)>>,
    pub ingress_ticks: Vec<Vec<(usize, f64)>>,
    pub grid: Vec<Vec<f64>>,
}

/// `j in d` / `d[j]` on a tick map (sorted by `j` when built by
/// `build_chord_layout`; falls back to a scan otherwise).
fn tick_lookup(ticks: &[Vec<(usize, f64)>], i: usize, j: usize) -> Option<f64> {
    let row = ticks.get(i)?;
    match row.binary_search_by_key(&j, |e| e.0) {
        Ok(k) => Some(row[k].1),
        Err(_) => row.iter().find(|e| e.0 == j).map(|e| e.1),
    }
}

impl ChordLayout {
    pub fn tick_angle(&self, i: usize, j: usize) -> f64 {
        if let Some(a) = tick_lookup(&self.tick_angles, i, j) {
            return a;
        }
        if let Some(arc) = self.arcs.get(i) {
            return (arc.start_angle + arc.end_angle) / 2.0;
        }
        0.0
    }
    pub fn egress_tick_angle(&self, i: usize, j: usize) -> f64 {
        tick_lookup(&self.egress_ticks, i, j).unwrap_or_else(|| self.tick_angle(i, j))
    }
    pub fn ingress_tick_angle(&self, i: usize, j: usize) -> f64 {
        tick_lookup(&self.ingress_ticks, i, j).unwrap_or_else(|| self.tick_angle(i, j))
    }
    /// `ribbon_half_widths(i, j, max_count)` → `(src, dst)`.
    pub fn ribbon_half_widths(&self, i: usize, j: usize, max_count: f64) -> (f64, f64) {
        let count = self
            .grid
            .get(i)
            .and_then(|r| r.get(j))
            .copied()
            .unwrap_or(0.0);
        if count == 0.0 {
            return (0.0, 0.0);
        }
        let m = if max_count == 0.0 { 1.0 } else { max_count };
        let src = 0.75f64.max(RIBBON_MAX_HALF.min(RIBBON_MAX_HALF * (count / m)));
        let dst = 0.5f64.max(src * TAPER_DEST_RATIO);
        (src, dst)
    }
}

/// `_build_chord_layout(cores, grid)`: arcs sized by in+out volume (with a
/// floor sliver), fixed gaps, and per-pair tick positions within each arc.
pub fn build_chord_layout(cores: &[String], grid: &[Vec<f64>]) -> ChordLayout {
    let n = cores.len();
    let g = |i: usize, j: usize| grid.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
    let mut totals = vec![0.0f64; n];
    let mut out_totals = vec![0.0f64; n];
    let mut in_totals = vec![0.0f64; n];
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            let (gij, gji) = (g(i, j), g(j, i));
            out_totals[i] += gij;
            in_totals[i] += gji;
            totals[i] += gij + gji;
        }
    }
    let grand_total = py_fsum(totals.iter().copied());
    let nf = n as f64;
    let gap = if n > 0 {
        GAP_RAD.min((PI * 1.5) / nf)
    } else {
        0.0
    };
    let available = 0.0f64.max(2.0 * PI - gap * nf);
    let min_arc = if n > 0 {
        MIN_ARC_RAD.min(available / nf)
    } else {
        0.0
    };
    let floor_total = min_arc * nf;
    let remaining = 0.0f64.max(available - floor_total);
    let arc_sizes: Vec<f64> = if grand_total > 0.0 {
        totals
            .iter()
            .map(|t| min_arc + remaining * (t / grand_total))
            .collect()
    } else {
        totals.iter().map(|_| min_arc + remaining / nf).collect()
    };

    let mut arcs = Vec::with_capacity(n);
    let mut angle = -PI / 2.0;
    for i in 0..n {
        let start_angle = angle;
        let end_angle = start_angle + arc_sizes[i];
        arcs.push(ChordArc {
            core: cores[i].clone(),
            index: i,
            start_angle,
            end_angle,
            total: totals[i],
            out_total: out_totals[i],
            in_total: in_totals[i],
        });
        angle = end_angle + gap;
    }

    let place = |links: &[(usize, f64)], arc: &ChordArc| -> Vec<(usize, f64)> {
        let link_total = py_fsum(links.iter().map(|l| l.1));
        let span = arc.end_angle - arc.start_angle;
        let mut cursor = arc.start_angle;
        let mut out = Vec::with_capacity(links.len());
        for &(j, mag) in links {
            let sl = if link_total > 0.0 {
                span * (mag / link_total)
            } else {
                span / links.len() as f64
            };
            out.push((j, cursor + sl / 2.0));
            cursor += sl;
        }
        out
    };
    let mut tick_angles = Vec::with_capacity(n);
    let mut egress_ticks = Vec::with_capacity(n);
    let mut ingress_ticks = Vec::with_capacity(n);
    for (i, arc) in arcs.iter().enumerate() {
        let (mut combined, mut egress, mut ingress) = (vec![], vec![], vec![]);
        for j in 0..n {
            if j == i {
                continue;
            }
            let (gij, gji) = (g(i, j), g(j, i));
            if gij + gji > 0.0 {
                combined.push((j, gij + gji));
            }
            if gij > 0.0 {
                egress.push((j, gij));
            }
            if gji > 0.0 {
                ingress.push((j, gji));
            }
        }
        tick_angles.push(place(&combined, arc));
        egress_ticks.push(place(&egress, arc));
        ingress_ticks.push(place(&ingress, arc));
    }
    ChordLayout {
        arcs,
        tick_angles,
        egress_ticks,
        ingress_ticks,
        grid: grid.to_vec(),
    }
}

/// `_chord_ring_geometry(radius)` → `(r_egress, r_ingress, r_ribbon)`.
pub fn ring_geometry(radius: f64) -> (f64, f64, f64) {
    let r_egress = radius;
    let r_ingress = r_egress - ARC_OUTER - 2.0;
    let r_ribbon = r_ingress - ARC_INNER / 2.0 - 2.0;
    (r_egress, r_ingress, r_ribbon)
}

/// `_chord_hit_ring(dist, radius)` → `Some("egress" | "ingress")`.
pub fn hit_ring(dist: f64, radius: f64) -> Option<&'static str> {
    let (r_egress, r_ingress, _) = ring_geometry(radius);
    if (dist - r_egress).abs() <= ARC_OUTER / 2.0 + 3.0 {
        return Some("egress");
    }
    if (dist - r_ingress).abs() <= ARC_INNER / 2.0 + 3.0 {
        return Some("ingress");
    }
    None
}

/// `_chord_label_nice_step(raw)`: round a label stride up to 1/2/5×10^k.
pub fn label_nice_step(raw: i64) -> i64 {
    let n = raw.max(1);
    if n <= 1 {
        return 1;
    }
    let mag = 10i64.pow((n as f64).log10().floor() as u32);
    for mult in [1i64, 2, 5, 10] {
        let nice = mult.saturating_mul(mag);
        if nice >= n {
            return nice;
        }
    }
    n
}

/// `_chord_label_step(n_cores, min_px=, span_px=)`: label stride (1 keeps
/// every name); `min_px` / `span_px` raise it when glyphs would collide.
pub fn label_step(n_cores: usize, min_px: f64, span_px: f64) -> usize {
    let n = n_cores;
    let mut step: i64 = if n <= 16 {
        1
    } else if n <= 32 {
        2
    } else if n <= 64 {
        5
    } else if n <= 128 {
        8
    } else {
        10
    };
    if min_px > 0.0 && span_px > 0.0 && n > 0 {
        let per = span_px / n as f64;
        if per < min_px {
            let need = (min_px / per.max(1e-9)).ceil() as i64;
            step = step.max(label_nice_step(need));
        }
    }
    step.max(1) as usize
}

/// `_chord_label_visible(index, step, extra)`.
pub fn label_visible(index: usize, step: usize, extra: &[usize]) -> bool {
    if extra.contains(&index) {
        return true;
    }
    if step <= 1 {
        return true;
    }
    index.is_multiple_of(step)
}

/// `_CHORD_*` constants (parser.py).
pub const ARC_OUTER: f64 = 12.0;
pub const ARC_INNER: f64 = 8.0;
pub const GAP_RAD: f64 = 0.03;
pub const MIN_ARC_RAD: f64 = 0.05;
pub const RIBBON_MAX_HALF: f64 = 7.0;
pub const TAPER_DEST_RATIO: f64 = 0.4;
/// `_CHORD_GRAD_SOURCE_STOP`: ribbon gradient stop (source colour share).
pub const GRAD_SOURCE_STOP: f64 = 0.7;
