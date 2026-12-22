//! CPU LOAD graph (port of `mainwindow._CpuLoadGraph`).

use crate::doc::Doc;
use crate::theme::*;
use btf_core::names::*;
use btf_core::timefmt::format_time;
use btf_core::BtfTrace;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use std::collections::HashMap;

pub const NUM_BINS: usize = 1024;
pub const TITLE_H: f32 = 22.0;
pub const ROW_GAP: f32 = 2.0;
pub const COLLAPSED_H: f32 = 20.0;
pub const PCT_COL_MIN: f32 = 72.0;
pub const PCT_COL_PAD: f32 = 6.0;
pub const MAX_VISIBLE_ROWS: usize = 8;

#[derive(Default)]
pub struct CpuBins {
    pub bin_w: f64,
    pub core: HashMap<String, Vec<f32>>,
    pub task: HashMap<String, Vec<f32>>,
    pub task_core: HashMap<String, HashMap<String, Vec<f32>>>,
    pub total: Vec<f32>,
}

fn acc(
    busy: &mut [f64],
    diff: &mut [f64],
    b0: usize,
    b1: usize,
    first_c: f64,
    last_c: f64,
    bin_w: f64,
) {
    busy[b0] += first_c;
    if b1 > b0 {
        busy[b1] += last_c.max(0.0);
        if b1 > b0 + 1 {
            diff[b0 + 1] += bin_w;
            diff[b1] -= bin_w;
        }
    }
}

fn materialise(mut busy: Vec<f64>, diff: &[f64], inv: f64) -> Vec<f32> {
    let mut run = 0.0;
    for i in 0..busy.len() {
        run += diff[i];
        busy[i] += run;
    }
    busy.into_iter()
        .map(|v| (v * inv).clamp(0.0, 1.0) as f32)
        .collect()
}

/// `_compute_bins`
pub fn compute_bins(t: &BtfTrace) -> CpuBins {
    let n = NUM_BINS;
    let t_min = t.time_min as f64;
    let span = (t.time_max - t.time_min).max(1) as f64;
    let bin_w = span / n as f64;
    type Acc = (Vec<f64>, Vec<f64>);
    let new = || -> Acc { (vec![0.0; n], vec![0.0; n + 2]) };
    let mut core: HashMap<String, Acc> = t.core_names.iter().map(|c| (c.clone(), new())).collect();
    let mut task: HashMap<String, Acc> = HashMap::new();
    let mut task_core: HashMap<String, HashMap<String, Acc>> = HashMap::new();
    let mut name_cache: HashMap<&str, (String, bool)> = HashMap::new();
    for seg in &t.segments {
        let (mk, skip) = name_cache
            .entry(&seg.task)
            .or_insert_with(|| {
                let name = task_name_part(&seg.task);
                (
                    task_merge_key(&seg.task),
                    is_idle_task_name(&name) || name.to_uppercase() == "TICK",
                )
            })
            .clone();
        let b0 = (((seg.start as f64 - t_min) / bin_w) as i64).clamp(0, n as i64 - 1) as usize;
        let b1 = (((seg.end as f64 - t_min) / bin_w) as i64).clamp(0, n as i64 - 1) as usize;
        let first_end = t_min + (b0 + 1) as f64 * bin_w;
        let first_c = (seg.end as f64).min(first_end) - seg.start as f64;
        let last_c = seg.end as f64 - (t_min + b1 as f64 * bin_w);
        if !skip {
            if let Some((b, d)) = core.get_mut(&*seg.core) {
                acc(b, d, b0, b1, first_c, last_c, bin_w);
            }
        }
        let (b, d) = task.entry(mk.clone()).or_insert_with(new);
        acc(b, d, b0, b1, first_c, last_c, bin_w);
        let (b, d) = task_core
            .entry(mk)
            .or_default()
            .entry(seg.core.to_string())
            .or_insert_with(new);
        acc(b, d, b0, b1, first_c, last_c, bin_w);
    }
    let inv = 1.0 / bin_w;
    let mut out = CpuBins {
        bin_w,
        ..Default::default()
    };
    for c in &t.core_names {
        let (b, d) = core.remove(c).unwrap();
        out.core.insert(c.clone(), materialise(b, &d, inv));
    }
    for (mk, (b, d)) in task {
        out.task.insert(mk, materialise(b, &d, inv));
    }
    for (mk, m) in task_core {
        out.task_core.insert(
            mk,
            m.into_iter()
                .map(|(c, (b, d))| (c, materialise(b, &d, inv)))
                .collect(),
        );
    }
    let nc = t.core_names.len().max(1) as f32;
    if !t.core_names.is_empty() {
        out.total = (0..n)
            .map(|i| (t.core_names.iter().map(|c| out.core[c][i]).sum::<f32>() / nc).min(1.0))
            .collect();
    }
    out
}

pub enum RowKind {
    Total,
    Filtered,
    Core(String),
}

pub struct LoadRow {
    pub kind: RowKind,
    pub label: String,
    pub color: Color32,
}

/// `_get_rows`
pub fn rows(doc: &Doc, dark: bool, cb: bool) -> Vec<LoadRow> {
    let t = &doc.trace;
    let cores: Vec<&String> = t
        .core_names
        .iter()
        .filter(|c| doc.core_filter.is_empty() || doc.core_filter.contains(*c))
        .collect();
    let core_rows = || {
        cores
            .iter()
            .map(|c| LoadRow {
                kind: RowKind::Core((*c).clone()),
                label: (*c).clone(),
                color: core_color(c, dark, cb),
            })
            .collect()
    };
    if doc.locked_task.is_some() {
        return core_rows();
    }
    if doc.task_filter_active() {
        if !doc.core_view {
            return vec![LoadRow {
                kind: RowKind::Filtered,
                label: "CPU Load".into(),
                color: hex(0x4CAF50),
            }];
        }
        return core_rows();
    }
    if !doc.core_view {
        return vec![LoadRow {
            kind: RowKind::Total,
            label: "CPU Load".into(),
            color: hex(0x4CAF50),
        }];
    }
    core_rows()
}

fn aggregate(lists: Vec<&Vec<f32>>) -> Option<Vec<f32>> {
    if lists.is_empty() {
        return None;
    }
    let mut out = vec![0.0f32; NUM_BINS];
    for l in lists {
        for (o, v) in out.iter_mut().zip(l.iter()) {
            *o += v;
        }
    }
    Some(out.into_iter().map(|v| v.min(1.0)).collect())
}

pub fn bins_for_row(doc: &Doc, row: &RowKind) -> Option<Vec<f32>> {
    let b = &doc.cpu;
    match row {
        RowKind::Total => (!b.total.is_empty()).then(|| b.total.clone()),
        RowKind::Filtered => {
            let keys = doc.filtered_task_keys();
            let nc = doc.trace.core_names.len().max(1) as f32;
            aggregate(keys.iter().filter_map(|k| b.task.get(k)).collect())
                .map(|v| v.into_iter().map(|x| (x / nc).min(1.0)).collect())
        }
        RowKind::Core(c) => {
            if let Some(task) = &doc.locked_task {
                return b.task_core.get(task).and_then(|m| m.get(c)).cloned();
            }
            if doc.task_filter_active() {
                let keys = doc.filtered_task_keys();
                return aggregate(
                    keys.iter()
                        .filter_map(|k| b.task_core.get(k).and_then(|m| m.get(c)))
                        .collect(),
                );
            }
            b.core.get(c).cloned()
        }
    }
}

fn bin_range(doc: &Doc, lo: f64, hi: f64) -> (usize, usize) {
    let n = NUM_BINS as i64;
    let tm = doc.trace.time_min as f64;
    let mut b0 = (((lo - tm) / doc.cpu.bin_w) as i64).clamp(0, n - 1) as usize;
    let mut b1 = (((hi - tm) / doc.cpu.bin_w) as i64).clamp(0, n - 1) as usize;
    if b1 < b0 {
        std::mem::swap(&mut b0, &mut b1);
    }
    (b0, b1)
}

fn avg(doc: &Doc, bins: &Option<Vec<f32>>, lo: f64, hi: f64) -> f32 {
    let Some(b) = bins else { return 0.0 };
    let (b0, b1) = bin_range(doc, lo, hi);
    let s = &b[b0..=b1];
    if s.is_empty() {
        0.0
    } else {
        s.iter().sum::<f32>() / s.len() as f32
    }
}

pub fn row_h(doc: &Doc, r: &LoadRow, row_h: f32) -> f32 {
    match &r.kind {
        RowKind::Core(c) if doc.cpu_collapsed.contains(c) => COLLAPSED_H,
        _ => row_h,
    }
}

/// Height of the title bar and every row.
pub fn content_height(doc: &Doc, rows: &[LoadRow], rh: f32) -> f32 {
    TITLE_H + rows.iter().map(|r| row_h(doc, r, rh) + ROW_GAP).sum::<f32>()
}

/// Preferred pane height (`preferred_pane_height` capped at MAX_VISIBLE_ROWS rows).
pub fn preferred_height(doc: &Doc, rows: &[LoadRow], rh: f32) -> f32 {
    let content = content_height(doc, rows, rh) + 6.0;
    let max = TITLE_H + MAX_VISIBLE_ROWS as f32 * (rh + ROW_GAP) + 6.0;
    content.min(max)
}

fn dotted_hline(p: &egui::Painter, x0: f32, x1: f32, y: f32, c: Color32) {
    p.extend(Shape::dashed_line(
        &[Pos2::new(x0, y), Pos2::new(x1, y)],
        Stroke::new(1.0, c),
        1.0,
        2.0,
    ));
}

/// Paint the graph; `plot_right` is the right edge of the timeline plot area.
pub fn show(
    ui: &mut Ui,
    doc: &mut Doc,
    tk: &Tokens,
    cfg: &crate::app::ViewCfg,
    rect: Rect,
    plot_right: f32,
) {
    let dark = tk.dark;
    let bg = if dark { hex(0x1E1E1E) } else { hex(0xF5F5F5) };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, bg);
    let resp = ui.interact(rect, ui.scope_id().with("cpuload"), Sense::click());
    let lw = doc.label_width;
    let x0 = rect.left();
    let sepc = if dark { hex(0x444444) } else { hex(0xAAAAAA) };
    let txtc = if dark { hex(0xAAAAAA) } else { hex(0x444444) };
    let grdc = if dark { hex(0x2E2E2E) } else { hex(0xD0D0D0) };
    let pct_muted = if dark { hex(0x555555) } else { hex(0xAAAAAA) };
    let white = if dark { Color32::WHITE } else { hex(0x111111) };
    let green = hex(0x4CAF50);
    let fs = cfg.font_px;
    let f_norm = FontId::monospace(fs);
    let f_small = FontId::monospace((fs - 1.0).max(6.0));
    let f_pct = FontId::monospace((fs - 3.0).max(7.0));
    let (vlo, vhi) = doc.visible_range();
    let vspan = (vhi - vlo).max(1.0);
    let rows = rows(doc, dark, cfg.colorblind);

    // Title bar
    p.text(
        Pos2::new(x0 + 4.0, rect.top() + TITLE_H / 2.0),
        Align2::LEFT_CENTER,
        "CPU LOAD",
        f_norm.clone(),
        txtc,
    );
    let mut title_icon: Option<Rect> = None;
    if doc.core_view && doc.trace.core_names.len() > 1 {
        let all_exp = doc.cpu_collapsed.is_empty();
        let tw = p
            .layout_no_wrap("CPU LOAD".into(), f_norm.clone(), txtc)
            .size()
            .x;
        let r = Rect::from_min_size(
            Pos2::new(x0 + 4.0 + tw + 6.0, rect.top() + 5.0),
            Vec2::splat(12.0),
        );
        let data = if all_exp {
            crate::icons::IC_SECTIONS_COLLAPSE
        } else {
            crate::icons::IC_SECTIONS_EXPAND
        };
        crate::icons::ic(
            "cpu_sec",
            data,
            if dark { hex(0xAAAAAA) } else { hex(0x666666) },
            12.0,
        )
        .paint_at(ui, r);
        title_icon = Some(r);
    }
    p.line_segment(
        [
            Pos2::new(rect.left(), rect.top() + TITLE_H),
            Pos2::new(rect.right(), rect.top() + TITLE_H),
        ],
        Stroke::new(1.0, sepc),
    );

    let cursor_rng = doc.cursor_range();
    let axis_left = x0 + lw;
    let axis_span = (plot_right - axis_left - 1.0).max(1.0);
    // The time always runs sideways here. In the vertical layout the range
    // in view fills the graph, so its scale is not the timeline's.
    let stretch = if doc.vertical { axis_span / (doc.time_px() - 1.0).max(1.0) } else { 1.0 };
    let x_of = |d: &Doc, t: f64| axis_left + (d.time_to_x(t, x0) - axis_left) * stretch;
    let tl_x = |x: f32| axis_left + (x - axis_left) / stretch;
    let mut ry = rect.top() + TITLE_H;
    let mut row_rects: Vec<(Rect, Option<String>)> = Vec::new();
    let mut load_rows: Vec<(f32, f32, Option<Vec<f32>>, bool)> = Vec::new();
    for r in &rows {
        let rh = row_h(doc, r, cfg.cpu_row_h);
        if ry >= rect.bottom() {
            break;
        }
        let eh = rh.min(rect.bottom() - ry);
        let collapsed = matches!(&r.kind, RowKind::Core(c) if doc.cpu_collapsed.contains(c));
        let bins = bins_for_row(doc, &r.kind);
        let mut pct = format!("{:.0}%", avg(doc, &bins, vlo, vhi) * 100.0);
        if let Some((a, b)) = cursor_rng {
            pct = format!(
                "{pct} · C:{:.0}%",
                avg(doc, &bins, a as f64, b as f64) * 100.0
            );
        }
        let dot_r = 5.0f32.min((eh / 4.0).floor());
        let cy = ry + (eh / 2.0).floor();
        p.text(
            Pos2::new(x0 + 2.0, cy),
            Align2::LEFT_CENTER,
            if collapsed { "▶" } else { "▼" },
            if collapsed {
                f_small.clone()
            } else {
                f_norm.clone()
            },
            white,
        );
        let dcx = x0 + 20.0 + dot_r;
        p.circle_filled(Pos2::new(dcx, cy), dot_r, r.color);
        let name_x = dcx + dot_r + 4.0;
        let pct_w = p.layout_no_wrap(pct.clone(), f_pct.clone(), green).size().x;
        let pct_col = (pct_w + PCT_COL_PAD)
            .max(PCT_COL_MIN)
            .min((lw - (name_x - x0) - 8.0).max(PCT_COL_MIN));
        let name_w = (lw - (name_x - x0) - pct_col - 6.0).max(0.0);
        let g = crate::timeline::elide(
            &p,
            &r.label,
            if collapsed {
                f_small.clone()
            } else {
                f_norm.clone()
            },
            white,
            name_w,
        );
        p.galley(Pos2::new(name_x, cy - g.size().y / 2.0), g, white);
        p.text(
            Pos2::new(x0 + lw - 4.0, cy),
            Align2::RIGHT_CENTER,
            &pct,
            f_pct.clone(),
            green,
        );
        if !collapsed {
            p.text(
                Pos2::new(axis_left + 3.0, ry + eh),
                Align2::LEFT_BOTTOM,
                "0",
                f_pct.clone(),
                pct_muted,
            );
            for pc in [0.25f32, 0.5, 0.75, 1.0] {
                let gy = ry + eh - 1.0 - (pc * eh).floor();
                dotted_hline(&p, axis_left + 1.0, plot_right, gy, grdc);
                if pc < 1.0 {
                    p.text(
                        Pos2::new(axis_left + 3.0, gy),
                        Align2::LEFT_BOTTOM,
                        format!("{}", (pc * 100.0) as i32),
                        f_pct.clone(),
                        pct_muted,
                    );
                }
            }
            if let Some(b) = &bins {
                let n = NUM_BINS as f64;
                let bi_per_px = vspan / axis_span as f64 / doc.cpu.bin_w;
                let mut bif = ((vlo - doc.trace.time_min as f64) / doc.cpu.bin_w).max(0.0);
                let bottom = ry + eh;
                let mut sx = axis_left;
                let mut run_start = sx;
                let mut run_bi: i64 = -1;
                let limit = plot_right.min(rect.right());
                let flush = |s: f32, e: f32, bi: i64| {
                    if bi < 0 {
                        return;
                    }
                    let load = b[bi as usize];
                    if load <= 0.001 {
                        return;
                    }
                    let bh = (load * eh).floor().max(1.0);
                    p.rect_filled(
                        Rect::from_min_max(Pos2::new(s, bottom - bh), Pos2::new(e, bottom)),
                        0.0,
                        r.color,
                    );
                };
                while sx < limit {
                    let bi = (bif as i64).clamp(0, n as i64 - 1);
                    if bi != run_bi {
                        flush(run_start, sx, run_bi);
                        run_start = sx;
                        run_bi = bi;
                    }
                    bif += bi_per_px;
                    sx += 1.0;
                }
                flush(run_start, limit, run_bi);
            }
            if let Some((a, b)) = cursor_rng {
                let lo = vlo.max(a as f64);
                let hi = vhi.min(b as f64);
                if hi > lo {
                    let sx0 = x_of(doc, lo);
                    let sx1 = x_of(doc, hi);
                    let shade = if dark {
                        rgba(68, 153, 255, 72)
                    } else {
                        rgba(42, 111, 178, 58)
                    };
                    p.rect_filled(
                        Rect::from_min_max(Pos2::new(sx0, ry + 1.0), Pos2::new(sx1, ry + eh - 1.0)),
                        0.0,
                        shade,
                    );
                }
            }
        }
        p.line_segment(
            [
                Pos2::new(rect.left(), ry + eh),
                Pos2::new(rect.right(), ry + eh),
            ],
            Stroke::new(1.0, sepc),
        );
        let key = if let RowKind::Core(c) = &r.kind {
            Some(c.clone())
        } else {
            None
        };
        row_rects.push((
            Rect::from_min_max(Pos2::new(x0, ry), Pos2::new(x0 + lw, ry + eh)),
            key,
        ));
        load_rows.push((ry, eh, bins, collapsed));
        ry += rh + ROW_GAP;
    }
    let top = rect.top() + TITLE_H;
    let vline = |x: f32, c: Color32, dashed: bool, w: f32| {
        if x < axis_left || x >= plot_right {
            return;
        }
        if dashed {
            p.extend(Shape::dashed_line(
                &[Pos2::new(x, top), Pos2::new(x, rect.bottom())],
                Stroke::new(w, c),
                4.0,
                2.0,
            ));
        } else {
            p.line_segment(
                [Pos2::new(x, top), Pos2::new(x, rect.bottom())],
                Stroke::new(w, c),
            );
        }
    };
    for m in doc.all_marks() {
        let x = x_of(doc, m.ns as f64);
        vline(
            x,
            m.color(),
            !m.bookmark,
            if m.bookmark { 1.2 } else { 1.0 },
        );
    }
    for (i, c) in doc.cursors.iter().enumerate() {
        vline(
            x_of(doc, *c as f64),
            cursor_color(dark, i),
            true,
            1.2,
        );
    }
    p.line_segment(
        [
            Pos2::new(axis_left, rect.top()),
            Pos2::new(axis_left, rect.bottom()),
        ],
        Stroke::new(1.0, sepc),
    );

    // hover overlay
    let pointer = crate::win::pointer(ui);
    if let Some(pos) = pointer {
        if rect.contains(pos) && pos.x >= axis_left && pos.x < plot_right {
            doc.hover_ns = Some(doc.x_to_time(tl_x(pos.x), x0) as i64);
        }
    } else if ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| rect.contains(q)) {
        // Covered by a window.
        doc.hover_ns = None;
    }
    if let Some(hns) = doc.hover_ns {
        let sx = x_of(doc, hns as f64);
        let hov = if dark {
            rgba(255, 255, 255, 80)
        } else {
            rgba(0, 102, 204, 200)
        };
        vline(sx, hov, true, 1.0);
        if sx >= axis_left && sx < plot_right {
            for (ry, eh, bins, collapsed) in &load_rows {
                if *collapsed {
                    continue;
                }
                let load = bins
                    .as_ref()
                    .map(|b| b[bin_range(doc, hns as f64, hns as f64).0])
                    .unwrap_or(0.0);
                let primary = pointer
                    .map(|p| p.y >= *ry && p.y < ry + eh && rect.contains(p))
                    .unwrap_or(false);
                let txt = if primary {
                    format!(
                        "{:.0}% · {}",
                        load * 100.0,
                        format_time(hns as f64, &doc.trace.time_scale, cfg.time_decimals)
                    )
                } else {
                    format!("{:.0}%", load * 100.0)
                };
                let f = FontId::monospace((fs - if primary { 1.0 } else { 2.0 }).max(7.0));
                let tw = p.layout_no_wrap(txt.clone(), f.clone(), white).size().x + 8.0;
                let bx = (sx - tw / 2.0)
                    .min(plot_right - tw - 2.0)
                    .max(axis_left + 2.0);
                let by = ry + 2.0;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(bx, by), Vec2::new(tw, 12.0)),
                    2.0,
                    if dark {
                        rgba(40, 40, 40, 210)
                    } else {
                        rgba(255, 255, 255, 230)
                    },
                );
                p.text(
                    Pos2::new(bx + 4.0, by + 6.0),
                    Align2::LEFT_CENTER,
                    txt,
                    f,
                    if dark { Color32::WHITE } else { hex(0x111111) },
                );
            }
        }
    }

    // clicks: title icon → expand/collapse all; label → toggle row
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if title_icon
                .map(|r| r.expand(2.0).contains(pos))
                .unwrap_or(false)
            {
                if doc.cpu_collapsed.is_empty() {
                    doc.cpu_collapsed = doc.trace.core_names.iter().cloned().collect();
                } else {
                    doc.cpu_collapsed.clear();
                }
            } else if let Some((_, Some(core))) = row_rects.iter().find(|(r, _)| r.contains(pos)) {
                if !doc.cpu_collapsed.remove(core) {
                    doc.cpu_collapsed.insert(core.clone());
                }
            } else if pos.x >= axis_left && pos.x < plot_right {
                let ns = doc.x_to_time(tl_x(pos.x), x0) as i64;
                doc.toggle_cursor_at(ns, cfg.max_cursors);
            }
        }
    }
    // wheel over the graph pans/zooms the timeline like the main view
    if resp.hovered() {
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
        if zoom != 1.0 {
            if let Some(pos) = pointer {
                doc.zoom_at(zoom as f64, tl_x(pos.x) - x0);
            }
        } else if scroll.x != 0.0 || scroll.y != 0.0 {
            let d = if scroll.x.abs() > scroll.y.abs() {
                scroll.x
            } else {
                scroll.y
            };
            doc.pan_time_px(-d as f64);
        }
    }
}
