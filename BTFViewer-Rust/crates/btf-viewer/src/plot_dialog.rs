//! Metrics plot dialog (`_MetricsPlotDialog`): scatter + histogram for one
//! Statistics metric, metric tabs, scope banner, histogram scale, exports.
//!
//! Drawing goes through [`Canvas`] so the same code paints the egui widget
//! and writes the SVG export (`_export_svg` renders the content widget).

use crate::notebook_dialog::{btn_w, combo_w, qbtn_at, qcombo_at, qprimary_at, reg, text_at};
use crate::theme::{control_h, hex, readable_on, with_alpha, Tokens, R_MD};
use btf_core::plot::{self, hist, misc, Payload, PlotColor, PlotData, PlotRequest};
use btf_core::stats::StatsCtx;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// The size of the texts on the axes, and in the hover tip.
const SF: f32 = 11.0;
const TF: f32 = 12.0;
/// Around the content of the window, and the splitter between its charts.
const MARGIN: f32 = 16.0;
const HANDLE_H: f32 = 13.0;

/// The colours of a chart.
struct Look {
    bg: Color32,
    grid: Color32,
    txt: Color32,
    axis: Color32,
    /// One and the other hint in a chart: the pointer, the running total.
    accent: Color32,
    band: Color32,
}

fn look(dark: bool) -> Look {
    let tk = crate::theme::tokens(dark);
    Look { bg: tk.win_base, grid: tk.sep, txt: tk.fg_dim, axis: tk.control_border, accent: tk.accent_ui, band: with_alpha(ref_color(0xCE93D8, tk.win_base), 34) }
}

/// The colour of a line at a statistic, to be read on `bg`.
fn ref_color(rgb: u32, bg: Color32) -> Color32 {
    readable_on(bg, hex(rgb), 3.6)
}

/// What the dialog asks the main window to do.
pub enum PlotEvent {
    /// `plot_point_clicked(payload, mark_ns, note)` → jump + annotate.
    Point {
        payload: Payload,
        mark_ns: i64,
        note: String,
        ends: Option<(i64, i64)>,
    },
    /// "Open Heatmap" / "Open Chord" for a core pair.
    Inspector {
        from: String,
        to: String,
        chord: bool,
    },
    /// Export PNG: grab this screen rect (points) and save it (`path`:
    /// skip the file dialog).
    ExportPng {
        rect: Rect,
        title: String,
        path: Option<std::path::PathBuf>,
    },
    /// Export SVG: the rendered content as SVG text.
    ExportSvg {
        svg: String,
        title: String,
        path: Option<std::path::PathBuf>,
    },
    /// The settings of the tag channel shown.
    TagMenu { channel: String, at: Pos2 },
    /// "Query with AI…" → `query_ai_requested("investigate", extra)`.
    QueryAi { extra: String },
}

#[derive(Default)]
pub struct PlotDialog {
    pub open: bool,
    pub req: PlotRequest,
    data: Option<PlotData>,
    /// (trace ptr, scope, n cursors) the data was built for.
    scope_key: Option<(u64, Option<(i64, i64)>, usize)>,
    /// The plots of the traces in other tabs, by the trace's uid: open again
    /// with their tab.
    kept: std::collections::HashMap<u64, PlotRequest>,
    banner: (bool, String, String),
    hist_mode: usize,
    hist_zoom: PlotZoom,
    /// Of the samples over time.
    time_zoom: PlotZoom,
    model: Option<((usize, Option<hist::View>), Option<hist::HistModel>)>,
    sstats: Option<(hist::ScatterStats, hist::ScatterAxis)>,
    tag_prefs: Option<misc::TagPrefs>,
    highlight: Option<usize>,
    hover: Option<usize>,
    cross: Option<usize>,
    hist_hover: Option<usize>,
    /// Scatter share of the scatter + histogram height.
    split: Option<f32>,
    reposition: bool,
    time_scale: String,
    /// Content rect of the last frame (test exports).
    content_rect: Option<Rect>,
    /// Test hook: export PNG + SVG into this folder on the next frame.
    pub test_export: Option<std::path::PathBuf>,
}

fn scope_key(cx: &StatsCtx) -> (u64, Option<(i64, i64)>, usize) {
    let scope = match (cx.lo, cx.hi) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    (cx.t.uid(), scope, cx.n_cur)
}

impl PlotDialog {
    /// `_open_plot`: build and show; `false` (nothing shown) when there is no
    /// data, exactly like Python's early returns.
    pub fn open_req(&mut self, cx: &StatsCtx, req: PlotRequest) -> bool {
        let Some(d) = plot::build_nonempty(cx, &req) else {
            return false;
        };
        self.leave_other(cx.t.uid());
        self.kept.remove(&cx.t.uid());
        self.req = req;
        self.req.preemptor = d.preemptor.clone().or(self.req.preemptor.take());
        self.open = true;
        self.reposition = true;
        self.split = None;
        self.set_data(cx, d);
        true
    }

    fn set_data(&mut self, cx: &StatsCtx, d: PlotData) {
        self.time_scale = cx.ts().to_string();
        self.scope_key = Some(scope_key(cx));
        self.banner = plot::scope_banner(cx);
        self.tag_prefs = (d.kind == "tag").then(|| misc::tag_chart_preferences(cx.t, &d.mk));
        let ys: Vec<f64> = d.points.iter().map(|p| p.y).collect();
        let xs: Vec<i64> = d.points.iter().map(|p| p.x).collect();
        self.sstats = (!ys.is_empty()).then(|| {
            (
                hist::scatter_stats(&ys),
                hist::scatter_axis(
                    &xs,
                    &ys,
                    &self.time_scale,
                    plot::y_as_time(&d.kind),
                    self.tag_prefs.as_ref(),
                ),
            )
        });
        // update_data resets the histogram scale to Auto, and shows all of
        // other samples.
        let same = self.data.as_ref().is_some_and(|o| {
            o.kind == d.kind && o.points.len() == d.points.len() && o.points.iter().zip(&d.points).all(|(a, b)| a.x == b.x && a.y == b.y)
        });
        if !same {
            self.hist_mode = 0;
            self.hist_zoom = PlotZoom::default();
            self.time_zoom = PlotZoom::default();
            self.highlight = None;
        }
        self.model = None;
        self.hover = None;
        self.cross = None;
        self.hist_hover = None;
        self.data = Some(d);
    }

    /// Another trace than `uid` is in front no more: closes its plot, and
    /// keeps what it was (`capture_plot_session` + `clear_plot_session`).
    pub fn leave_other(&mut self, uid: u64) {
        if let Some((of, ..)) = self.scope_key.filter(|k| self.open && k.0 != uid) {
            self.kept.insert(of, self.req.clone());
            self.close();
        }
    }

    /// Is there a plot to show, or to open again, for the trace `uid`?
    pub fn wanted(&self, uid: u64) -> bool {
        self.open || self.kept.contains_key(&uid)
    }

    /// `_refresh_open_plot`: live update when the cursor scope changes, and
    /// the plot of the tab in front (`restore_plot_session`).
    pub fn refresh_if_scope_changed(&mut self, cx: &StatsCtx) {
        let uid = cx.t.uid();
        self.leave_other(uid);
        if !self.open {
            if let Some(req) = self.kept.remove(&uid) {
                self.open_req(cx, req);
            }
            return;
        }
        if self.scope_key != Some(scope_key(cx)) {
            self.rebuild(cx);
        }
    }

    /// `_refresh_open_plot`: the data changed.
    pub fn refresh(&mut self, cx: &StatsCtx) {
        if self.open && self.scope_key.map(|k| k.0) == Some(cx.t.uid()) {
            self.rebuild(cx);
        }
    }

    /// Without samples in this range an empty chart, not that of the old range.
    fn rebuild(&mut self, cx: &StatsCtx) {
        let d = plot::build(cx, &self.req).or_else(|| {
            let old = self.data.as_ref()?;
            let mut title = old.title.clone();
            if old.kind.starts_with("pair_") {
                // This title counts the migrations of the old range.
                if let (Some(a), Some(b)) = (title.find(" · "), title.rfind(" — ")) {
                    if a < b {
                        title.replace_range(a..b, "");
                    }
                }
            }
            Some(PlotData { kind: old.kind.clone(), mk: old.mk.clone(), title, color: old.color.clone(), points: vec![], preemptor: old.preemptor.clone() })
        });
        if let Some(d) = d {
            self.set_data(cx, d);
        }
    }

    /// `_on_plot_tab_changed`: switch metric in place; keep the old tab when
    /// the new one has nothing to show.
    fn switch_tab(&mut self, cx: &StatsCtx, kind: &str) {
        let mut req = self.req.clone();
        req.kind = kind.to_string();
        if let Some(d) = plot::build_nonempty(cx, &req) {
            self.req = req;
            self.set_data(cx, d);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.data = None;
        self.scope_key = None;
        self.highlight = None;
    }

    /// The number of the clicked point, and of the points.
    #[cfg(test)]
    pub fn clicked(&self) -> (Option<usize>, usize) {
        (self.highlight, self.data.as_ref().map_or(0, |d| d.points.len()))
    }

    #[cfg(test)]
    pub fn heading(&self) -> (String, String) {
        (self.data.as_ref().map_or(String::new(), |d| d.title.clone()), self.banner.2.clone())
    }

    fn model(&mut self) -> Option<&hist::HistModel> {
        let d = self.data.as_ref()?;
        let key = (self.hist_mode, self.hist_zoom.view);
        if self.model.as_ref().map(|m| m.0) != Some(key) {
            // `_HistogramWidget` keeps its values sorted.
            let mut ys: Vec<f64> = d.points.iter().map(|p| p.y).collect();
            ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mode = ["auto", "linear", "percentile", "log"][self.hist_mode];
            let m = hist::build_model(
                &ys,
                &self.time_scale,
                mode,
                plot::y_as_time(&d.kind),
                plot::show_variability(&d.kind),
                self.hist_zoom.view,
            );
            self.model = Some((key, m));
        }
        self.model.as_ref().and_then(|m| m.1.as_ref())
    }

    /// Show the dialog. `cx` is the current stats context (tab switches
    /// rebuild with it).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        cx: Option<&StatsCtx>,
        tk: &Tokens,
        colorblind: bool,
    ) -> Vec<PlotEvent> {
        let mut ev = vec![];
        if !self.open || self.data.is_none() {
            return ev;
        }
        let title = self
            .data
            .as_ref()
            .map(|d| d.title.clone())
            .unwrap_or_default();
        let ai_title = title.clone();
        let mut open = true;
        let id = egui::Id::unique("metrics_plot_dialog");
        crate::win::activate(ctx, egui::Order::Middle, id, false);
        let mut win = crate::win::framed(ctx, id, "Metrics plot", tk.win_bg)
            .default_size(crate::win::fit(ctx, Vec2::new(900.0, 700.0)))
            .min_size(crate::win::fit(ctx, Vec2::new(600.0, 480.0)));
        if self.reposition {
            let size = crate::win::fit(ctx, Vec2::new(900.0, 700.0));
            win = crate::win::opening(ctx, egui::Order::Middle, id, "Metrics plot", None, size).apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut close_clicked = crate::win::esc(ctx, id);
        let mut tab_click: Option<String> = None;
        win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let c = crate::win::title(ui, &title, &mut open);
            ui.allocate_rect(c, Sense::hover());
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(c.shrink2(Vec2::new(MARGIN, 14.0))));
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            let px = crate::fonts::px(ui);
            let btn_h = control_h(px);
            let button = |ui: &mut egui::Ui, s: &str, enabled: bool, main: bool| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(btn_w(ui, px, s) + if main { 4.0 } else { 0.0 }, btn_h), Sense::hover());
                let id = ui.scope_id().with(("plot_button", s));
                if main { qprimary_at(ui, tk, px, r, s, enabled, id) } else { qbtn_at(ui, tk, px, r, s, enabled, id) }
            };
            let d_kind = self
                .data
                .as_ref()
                .map(|d| d.kind.clone())
                .unwrap_or_default();
            if d_kind == "tag" {
                ui.horizontal(|ui| {
                    ui.label("Representation");
                    let format = self.tag_prefs.as_ref().map_or("", |p| &p.format);
                    let r = crate::tag_menu::button(ui, &misc::tag_format_label(format));
                    if r.clicked() {
                        ev.push(PlotEvent::TagMenu { channel: self.req.mk.clone(), at: r.rect.left_bottom() });
                    }
                });
            }
            if let Some(tabs) = plot::tabs(&d_kind) {
                let names: Vec<&str> = tabs.iter().map(|t| t.1).collect();
                let w = crate::form::segmented_w(ui, px, &names).min(ui.available_width());
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, btn_h), Sense::hover());
                let sel = tabs.iter().position(|t| *t.0 == d_kind).unwrap_or(0);
                let id = ui.scope_id().with("plot_tabs");
                let tips: Vec<String> = names.iter().map(|n| format!("Show the {n} distribution")).collect();
                if let Some(i) = crate::form::segmented_tips_at(ui, tk, px, r, &names, &tips, sel, id) {
                    tab_click = Some(tabs[i].0.to_string());
                }
            }
            scope_banner(ui, tk, &self.banner);
            // ---- content: scatter / splitter / histogram panel
            let avail = ui.available_size();
            let content = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(avail.x, (avail.y - btn_h - 12.0).max(300.0)),
            );
            ui.allocate_rect(content, Sense::hover());
            self.content_ui(ui, content, tk, colorblind, &mut ev);
            self.content_rect = Some(content);
            if let Some(dir) = self.test_export.take().filter(|d| {
                // "editor": the button's own path, into the Snapshot Editor
                let ed = d.as_os_str() == "editor";
                if ed {
                    ev.push(PlotEvent::ExportPng { rect: content, title: title.clone(), path: None });
                }
                !ed
            }) {
                let svg = self.render_svg(ui.ctx(), content.size(), tk, colorblind);
                ev.push(PlotEvent::ExportSvg {
                    svg,
                    title: title.clone(),
                    path: Some(dir.join("plot.svg")),
                });
                ev.push(PlotEvent::ExportPng {
                    rect: content,
                    title: title.clone(),
                    path: Some(dir.join("plot.png")),
                });
            }
            // ---- button row
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if button(ui, "Export PNG", true, false).clicked() {
                    ev.push(PlotEvent::ExportPng {
                        rect: content,
                        title: title.clone(),
                        path: None,
                    });
                }
                if button(ui, "Export SVG", true, false).clicked() {
                    let svg = self.render_svg(ui.ctx(), content.size(), tk, colorblind);
                    ev.push(PlotEvent::ExportSvg {
                        svg,
                        title: title.clone(),
                        path: None,
                    });
                }
                if let Some((fc, tc)) = d_kind
                    .starts_with("pair_")
                    .then(|| misc_pair(&self.req.mk))
                    .flatten()
                {
                    if button(ui, "Open Heatmap", true, false)
                        .on_hover_text(
                            "Open the Migration & Corridor Inspector focused on this core pair",
                        )
                        .clicked()
                    {
                        ev.push(PlotEvent::Inspector {
                            from: fc.clone(),
                            to: tc.clone(),
                            chord: false,
                        });
                    }
                    if button(ui, "Open Chord", true, false)
                        .on_hover_text(
                            "Open the Migration & Corridor Inspector with this pair highlighted",
                        )
                        .clicked()
                    {
                        ev.push(PlotEvent::Inspector {
                            from: fc,
                            to: tc,
                            chord: true,
                        });
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // `_query_plot_distribution_ai`.
                    let ai_on = crate::ai_panel::ai_enabled();
                    let ask = button(ui, "Ask AI about this", ai_on, true);
                    let ask = if ai_on { ask } else { ask.on_hover_text("Enable the AI Assistant in Settings → AI") };
                    if ask.clicked() {
                        ev.push(PlotEvent::QueryAi {
                            extra: format!(
                                "Explain this statistics distribution: metric={} task={} title={}. \
                                 Use query_raw_metric and search_timeline. Identify the tail, jitter, and the next Statistics page or timeline jump.",
                                self.req.kind, self.req.mk, ai_title
                            ),
                        });
                    }
                    if button(ui, "Close", true, false).clicked() {
                        close_clicked = true;
                    }
                });
            });
        });
        // `_format_plot_point_note` for a clicked point.
        if let (Some(cx), Some(d), Some(i)) = (cx, self.data.as_ref(), self.highlight) {
            for e in ev.iter_mut() {
                if let PlotEvent::Point { note, .. } = e {
                    if note.is_empty() {
                        *note = plot::point_note(
                            cx.t,
                            &d.kind,
                            &d.mk,
                            self.req.preemptor.as_deref(),
                            &d.points[i],
                        );
                    }
                }
            }
        }
        if let (Some(k), Some(cx)) = (tab_click, cx) {
            self.switch_tab(cx, &k);
        }
        if !open || close_clicked {
            self.close();
        }
        ev
    }

    pub fn content_ui(
        &mut self,
        ui: &mut egui::Ui,
        content: Rect,
        tk: &Tokens,
        colorblind: bool,
        ev: &mut Vec<PlotEvent>,
    ) {
        let handle_h = HANDLE_H;
        let total = content.height() - handle_h;
        let hist_min = 180.0;
        let scatter_min = 200.0;
        let frac = self.split.unwrap_or_else(|| {
            // `_fit_plot_panes`: histogram ≈ 42 %, at least 180 px.
            let hist = (total * 0.42).max(hist_min);
            ((total - hist).max(scatter_min)) / total
        });
        let scatter_h = (total * frac).clamp(scatter_min, (total - hist_min).max(scatter_min));
        let sc_rect = Rect::from_min_size(content.min, Vec2::new(content.width(), scatter_h));
        let handle = Rect::from_min_size(
            Pos2::new(content.left(), sc_rect.bottom()),
            Vec2::new(content.width(), handle_h),
        );
        let hp_rect = Rect::from_min_max(Pos2::new(content.left(), handle.bottom()), content.max);
        // splitter handle
        let hr = ui.interact(handle, ui.scope_id().with("plot_split"), Sense::drag());
        if hr.dragged() {
            if let Some(p) = hr.interact_pointer_pos() {
                let s = (p.y - content.top() - handle_h / 2.0)
                    .clamp(scatter_min, (total - hist_min).max(scatter_min));
                self.split = Some(s / total);
            }
        }
        if hr.hovered() || hr.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let hot = hr.hovered() || hr.dragged();
        ui.painter().rect_filled(Rect::from_center_size(handle.center(), Vec2::new(36.0, 3.0)), 1.5, if hot { tk.accent_ui } else { tk.control_border });
        // zoom of the samples over time, and what it shows
        let px = crate::fonts::px(ui);
        let sc_bar = Rect::from_min_size(sc_rect.min, Vec2::new(sc_rect.width(), control_h(px)));
        let time = self.time_axis();
        let mut zoom = self.time_zoom;
        zoom_buttons(ui, tk, px, sc_bar.min, time.as_ref().map(|t| &t.zoom), &mut zoom, "time");
        self.time_zoom = zoom;
        let said = sc_bar.with_min_x(sc_bar.left() + zoom_buttons_w(px) + 12.0);
        text_at(ui, said, time.as_ref().map_or("", |t| &t.caption), reg(px), tk.fg_dim);
        self.scatter_ui(ui, sc_rect.with_min_y(sc_bar.bottom() + 8.0), tk, colorblind, ev);
        // histogram toolbar + histogram
        let tb = Rect::from_min_size(hp_rect.min, Vec2::new(hp_rect.width(), control_h(px)));
        let y_time = self
            .data
            .as_ref()
            .map(|d| plot::y_as_time(&d.kind))
            .unwrap_or(true);
        let labels = [
            "Auto",
            "Linear",
            "p5–p95",
            if y_time { "Log duration" } else { "Log scale" },
        ];
        let said = text_at(ui, tb, "Histogram scale", reg(px), tk.fg_dim);
        let items: Vec<String> = labels.iter().map(|s| s.to_string()).collect();
        let r = Rect::from_min_size(Pos2::new(said.right() + 10.0, tb.top()), Vec2::new(combo_w(ui, px, &items), tb.height()));
        let id = ui.scope_id().with("plot_hist_scale");
        if let Some(i) = qcombo_at(ui, tk, px, r, &items, self.hist_mode, id) {
            self.hist_mode = i;
            self.hist_zoom = PlotZoom::default();
            self.hist_hover = None;
        }
        let at = Pos2::new(r.right() + 12.0, tb.top());
        let mut zoom = self.hist_zoom;
        zoom_buttons(ui, tk, px, at, self.model().map(|m| &m.zoom), &mut zoom, "histogram");
        self.hist_zoom = zoom;
        let h_rect = Rect::from_min_max(Pos2::new(hp_rect.left(), tb.bottom() + 8.0), hp_rect.max);
        self.hist_ui(ui, h_rect, tk, colorblind);
    }

    fn base_color(&self, dark: bool, colorblind: bool) -> Color32 {
        match self.data.as_ref().map(|d| &d.color) {
            Some(PlotColor::Task(raw)) => crate::theme::task_color(raw, dark, colorblind),
            Some(PlotColor::Core(c)) => crate::theme::core_color(c, dark, colorblind),
            Some(PlotColor::Interval(id)) => crate::theme::interval_color(id),
            Some(PlotColor::Tag(ch)) => tag_color(ch),
            Some(PlotColor::Hex(v)) => hex(*v),
            None => crate::theme::tokens(dark).accent_ui,
        }
    }

    fn time_axis(&self) -> Option<hist::TimeAxis> {
        let d = self.data.as_ref()?;
        hist::time_axis(d.points.iter().map(|p| p.x), &self.time_scale, self.time_zoom.view)
    }

    fn scatter_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        tk: &Tokens,
        colorblind: bool,
        ev: &mut Vec<PlotEvent>,
    ) {
        let resp = ui.interact(r, ui.scope_id().with("plot_scatter"), self.time_zoom.sense());
        let fonts_ctx = ui.ctx().clone();
        let geo = {
            let mut c = EguiCanvas {
                p: ui.painter_at(r),
                ctx: &fonts_ctx,
                k: crate::fonts::px(ui) / crate::app::UI_FONT_PX,
            };
            self.paint_scatter(&mut c, r, tk.dark, colorblind, true)
        };
        let Some(geo) = geo else { return };
        let on_point = resp.interact_pointer_pos().is_some_and(|p| geo.nearest(p, Some(8.0)).is_some());
        self.time_zoom.follow(ui, &resp, geo.area, &geo.time.zoom, !on_point);
        let dragged = self.time_zoom.drag.is_some();
        if resp.hovered() || dragged {
            ui.ctx().set_cursor_icon(if dragged { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Crosshair });
        }
        let (cross, hover) = match resp.hover_pos().filter(|_| !dragged && self.time_zoom.view == geo.time.zoom.view) {
            Some(p) => (geo.nearest(p, None), geo.nearest(p, Some(12.0))),
            None => (None, None),
        };
        if cross != self.cross || hover != self.hover {
            self.cross = cross;
            self.hover = hover;
            ui.ctx().request_repaint();
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Some(i) = geo.nearest(p, Some(8.0)) {
                    ev.extend(self.click_point(i, None));
                }
            }
        }
    }

    /// `_ScatterWidget.mousePressEvent` → `_on_plot_scatter_click` for point
    /// `i`: highlight it and, when clickable, ask for the jump. The note is
    /// filled in here when `t` is given, else by [`Self::show`].
    pub fn click_point(&mut self, i: usize, t: Option<&btf_core::BtfTrace>) -> Option<PlotEvent> {
        let d = self.data.as_ref()?;
        let pt = d.points.get(i)?;
        self.highlight = Some(i);
        if !plot::is_clickable(&d.kind, pt) {
            return None;
        }
        let note = t
            .map(|t| plot::point_note(t, &d.kind, &d.mk, self.req.preemptor.as_deref(), pt))
            .unwrap_or_default();
        Some(PlotEvent::Point {
            payload: pt.payload.clone(),
            mark_ns: plot::mark_ns(pt),
            note,
            ends: plot::endpoints(pt),
        })
    }

    /// `_ScatterWidget.paintEvent`. Returns the point geometry for hit tests.
    fn paint_scatter(
        &self,
        c: &mut dyn Canvas,
        r: Rect,
        dark: bool,
        colorblind: bool,
        interactive: bool,
    ) -> Option<ScatterGeo> {
        let d = self.data.as_ref()?;
        let (sf, tf) = text_sizes(c);
        let (w, h) = (r.width(), r.height());
        let y_time = plot::y_as_time(&d.kind);
        let Look { bg, grid, txt, axis: axln, accent, band } = look(dark);
        c.rrect(r, R_MD, bg, Stroke::new(1.0, grid));
        if d.points.is_empty() {
            c.text(
                r.center(),
                Align2::CENTER_CENTER,
                "No data in selected range",
                tf + 1.0,
                txt,
            );
            return None;
        }
        let (st, ax) = self.sstats.as_ref()?;
        let ml = ax.ylabels.iter().map(|l| c.text_width(l, sf)).fold(30.0f32, f32::max).round() + 18.0;
        let (mt, mb) = (16.0, sf + 20.0);
        let mr = ["min", "avg", "p5", "p50", "p95", "max"]
            .iter()
            .map(|l| c.text_width(l, sf))
            .fold(0.0f32, f32::max)
            .round()
            + 18.0;
        let pw = w - ml - mr;
        let ph = h - mt - mb;
        let time = self.time_axis()?;
        let (x0, xspan) = (time.zoom.axis.lo, time.zoom.axis.hi - time.zoom.axis.lo);
        let prefs = self.tag_prefs.clone().unwrap_or_default();
        let chart = |v: f64| {
            if y_time {
                v
            } else {
                misc::tag_transform(v, &prefs)
            }
        };
        let (y0, y1) = (ax.y0, ax.y1);
        let yspan = if y_time {
            if y1 > y0 {
                y1 - y0
            } else {
                1.0
            }
        } else {
            chart(y1) - chart(y0)
        };
        let sx = |x: f64| r.left() + ml + (((x - x0) / xspan * pw as f64) as i64) as f32;
        let sy = |y: f64| {
            r.top() + mt + ph - (((chart(y) - chart(y0)) / yspan * ph as f64) as i64) as f32
        };
        let (l, t) = (r.left(), r.top());
        for fi in 0..5 {
            let gy = t + mt + ((fi as f32 / 4.0 * ph) as i64) as f32;
            c.line(
                Pos2::new(l + ml, gy),
                Pos2::new(l + ml + pw, gy),
                Stroke::new(1.0, grid),
                Dash::Dot,
            );
        }
        c.line(
            Pos2::new(l + ml, t + mt),
            Pos2::new(l + ml, t + mt + ph),
            Stroke::new(1.0, axln),
            Dash::Solid,
        );
        c.line(
            Pos2::new(l + ml, t + mt + ph),
            Pos2::new(l + ml + pw, t + mt + ph),
            Stroke::new(1.0, axln),
            Dash::Solid,
        );
        for (fi, lbl) in ax.ylabels.iter().enumerate() {
            let gy = t + mt + ph - ((fi as f32 / 4.0 * ph) as i64) as f32;
            c.text(
                Pos2::new(l + ml - 8.0, gy),
                Align2::RIGHT_CENTER,
                lbl,
                sf,
                txt,
            );
        }
        let usual = ax.xlabels.iter().enumerate().map(|(i, name)| (x0 + xspan * i as f64 / 2.0, name));
        let ticks: Vec<(f64, &String)> = if time.zoom.view.is_none() { usual.collect() } else { time.ticks.iter().map(|t| (t.0, &t.1)).collect() };
        // Names that would touch the one before are left out.
        let mut used = f32::MIN;
        for (v, lbl) in ticks {
            let gx = sx(v);
            let half = c.text_width(lbl, sf) / 2.0;
            if gx - half < used + 6.0 {
                continue;
            }
            used = gx + half;
            c.text(
                Pos2::new(gx, t + mt + ph + 6.0),
                Align2::CENTER_TOP,
                lbl,
                sf,
                txt,
            );
        }
        if plot::show_variability(&d.kind) {
            let lo = y0.max(st.avg - st.stddev);
            let hi = y1.min(st.avg + st.stddev);
            let (top, bot) = (sy(hi), sy(lo));
            c.rect(
                Rect::from_min_size(Pos2::new(l + ml, top), Vec2::new(pw, (bot - top).max(1.0))),
                band,
            );
        }
        let mut refs = [(st.p95, "p95", 0xFF9800), (st.p50, "p50", 0x4CAF50), (st.p5, "p5", 0x29B6F6), (st.avg, "avg", 0xCE93D8)];
        // Of names at one height the larger is above.
        refs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut names = refs.map(|v| sy(v.0));
        spread(&mut names, sf + 2.0, t + mt + ph);
        for ((val, lbl, col), name) in refs.into_iter().zip(names) {
            let gy = sy(val);
            let col = ref_color(col, bg);
            c.line(
                Pos2::new(l + ml, gy),
                Pos2::new(l + ml + pw, gy),
                Stroke::new(1.0, col),
                Dash::Dash,
            );
            c.text(
                Pos2::new(l + ml + pw + 6.0, name),
                Align2::LEFT_CENTER,
                lbl,
                sf,
                col,
            );
        }
        let pts: Vec<Pos2> = d
            .points
            .iter()
            .map(|p| Pos2::new(sx(p.x as f64), sy(p.y)))
            .collect();
        let shown = |i: &usize| time.zoom.shows(d.points[*i].x as f64);
        if interactive {
            if let Some(i) = self.cross.filter(shown) {
                let p = pts[i];
                c.grad_line(
                    Pos2::new(p.x, t + mt),
                    Pos2::new(p.x, t + mt + ph),
                    accent,
                    210,
                );
                c.grad_line(
                    Pos2::new(l + ml, p.y),
                    Pos2::new(l + ml + pw, p.y),
                    accent,
                    210,
                );
            }
        }
        let base = self.base_color(dark, colorblind);
        for (i, (p, pt)) in pts.iter().zip(&d.points).enumerate().filter(|t| shown(&t.0)) {
            if interactive && self.highlight == Some(i) {
                c.circle(*p, 6.0, accent);
                c.circle(*p, 3.0, bg);
            } else {
                let col = pt.color.map(hex).unwrap_or(base);
                c.circle(*p, 3.0, with_alpha(col, 200));
            }
        }
        if interactive {
            if let Some(i) = self.hover.filter(shown) {
                let pt = &d.points[i];
                let ts = &self.time_scale;
                let line1 = if y_time {
                    btf_core::timefmt::format_time(pt.y, ts, 3)
                } else {
                    misc::format_tag_value(pt.y)
                };
                let line2 = format!("@ {}", btf_core::timefmt::format_time(pt.x as f64, ts, 3));
                tip_box(c, pts[i], r, &line1, &line2, dark);
            }
        }
        Some(ScatterGeo {
            pts,
            area: Rect::from_min_size(Pos2::new(l + ml, t + mt), Vec2::new(pw, ph)),
            time,
        })
    }

    fn hist_ui(&mut self, ui: &mut egui::Ui, r: Rect, tk: &Tokens, colorblind: bool) {
        let base = self.base_color(tk.dark, colorblind);
        let y_time = self
            .data
            .as_ref()
            .map(|d| plot::y_as_time(&d.kind))
            .unwrap_or(true);
        let empty = self
            .data
            .as_ref()
            .map(|d| d.points.is_empty())
            .unwrap_or(true);
        let ts = self.time_scale.clone();
        let mut hover = self.hist_hover;
        let mut zoom = self.hist_zoom;
        let m = self.model().cloned();
        hist_widget(
            ui,
            r,
            ui.scope_id().with("plot_hist"),
            empty,
            m.as_ref(),
            base,
            tk.dark,
            &ts,
            y_time,
            &mut hover,
            &mut zoom,
        );
        self.hist_hover = hover;
        self.hist_zoom = zoom;
    }

    /// `_HistogramWidget.paintEvent` for the dialog's samples.
    fn paint_hist(
        &mut self,
        c: &mut dyn Canvas,
        r: Rect,
        dark: bool,
        colorblind: bool,
        hover: Option<usize>,
    ) {
        let base = self.base_color(dark, colorblind);
        let y_time = self
            .data
            .as_ref()
            .map(|d| plot::y_as_time(&d.kind))
            .unwrap_or(true);
        let empty = self
            .data
            .as_ref()
            .map(|d| d.points.is_empty())
            .unwrap_or(true);
        let ts = self.time_scale.clone();
        let m = self.model().cloned();
        paint_hist_model(c, r, empty, m.as_ref(), base, dark, &ts, y_time, hover);
    }

    /// `_export_svg`: the content widget rendered to SVG.
    pub fn render_svg(
        &mut self,
        ctx: &egui::Context,
        size: Vec2,
        tk: &Tokens,
        colorblind: bool,
    ) -> String {
        let mut c = SvgCanvas {
            ctx,
            out: String::new(),
        };
        let handle_h = HANDLE_H;
        let total = size.y - handle_h;
        let frac = self
            .split
            .unwrap_or_else(|| ((total - (total * 0.42).max(180.0)).max(160.0)) / total);
        let scatter_h = (total * frac).clamp(160.0, (total - 180.0).max(160.0));
        let sc = Rect::from_min_size(Pos2::ZERO, Vec2::new(size.x, scatter_h));
        let hp = Rect::from_min_max(Pos2::new(0.0, scatter_h + handle_h), size.to_pos2());
        c.rect(Rect::from_min_size(Pos2::ZERO, size), tk.win_bg);
        let fg = tk.fg;
        let said = self.time_axis().map(|t| t.caption).unwrap_or_default();
        c.text(Pos2::new(0.0, 13.0), Align2::LEFT_CENTER, &said, 12.0, fg);
        self.paint_scatter(&mut c, sc.with_min_y(28.0), tk.dark, colorblind, false);
        c.text(
            Pos2::new(0.0, hp.top() + 13.0),
            Align2::LEFT_CENTER,
            "Histogram scale",
            12.0,
            fg,
        );
        let y_time = self
            .data
            .as_ref()
            .map(|d| plot::y_as_time(&d.kind))
            .unwrap_or(true);
        let labels = [
            "Auto",
            "Linear",
            "p5–p95",
            if y_time { "Log duration" } else { "Log scale" },
        ];
        c.text(
            Pos2::new(110.0, hp.top() + 13.0),
            Align2::LEFT_CENTER,
            labels[self.hist_mode],
            12.0,
            fg,
        );
        let hr = Rect::from_min_max(Pos2::new(0.0, hp.top() + 28.0), hp.max);
        self.paint_hist(&mut c, hr, tk.dark, colorblind, None);
        let title = self
            .data
            .as_ref()
            .map(|d| d.title.clone())
            .unwrap_or_default();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n<title>{}</title>\n<desc>Generated by BTFViewer</desc>\n{}</svg>\n",
            xml_escape(&title),
            c.out,
            w = size.x.round(),
            h = size.y.round()
        )
    }
}

/// `_parse_pair_plot_key` (`_PAIR_PLOT_KEY_SEP` is NUL).
fn misc_pair(key: &str) -> Option<(String, String)> {
    let (fc, tc) = key.split_once('\u{0}')?;
    (!fc.is_empty() && !tc.is_empty()).then(|| (fc.to_string(), tc.to_string()))
}

/// `_tag_color(channel)`.
fn tag_color(ch: &str) -> Color32 {
    let digit = ch
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>();
    let idx = digit
        .parse::<usize>()
        .map(|v| v % crate::theme::TAG_COLORS.len())
        .unwrap_or(0);
    hex(crate::theme::TAG_COLORS[idx])
}

struct ScatterGeo {
    pts: Vec<Pos2>,
    area: Rect,
    time: hist::TimeAxis,
}

impl ScatterGeo {
    /// `_nearest_point_index` (inside the plot area) / `_nearest_point`
    /// (within `threshold` px).
    fn nearest(&self, p: Pos2, threshold: Option<f32>) -> Option<usize> {
        if !self.area.contains(p) {
            return None;
        }
        let mut best = (f32::INFINITY, None);
        // Those beside the area are not in the view.
        let seen = self.area.x_range().expand(0.5);
        for (i, q) in self.pts.iter().enumerate().filter(|t| seen.contains(t.1.x)) {
            let d = (q.x - p.x).powi(2) + (q.y - p.y).powi(2);
            if d < best.0 {
                best = (d, Some(i));
            }
        }
        match threshold {
            Some(th) if best.0 > th * th => None,
            _ => best.1,
        }
    }
}

struct HitSlot {
    x: f32,
    w: f32,
    top: f32,
    bottom: f32,
    bar_top: f32,
}

fn tip_box(c: &mut dyn Canvas, anchor: Pos2, r: Rect, line1: &str, line2: &str, dark: bool) {
    let (_, tf) = text_sizes(c);
    let tw = c.text_width(line1, tf).max(c.text_width(line2, tf));
    let lh = tf + 4.0;
    let pad = 9.0;
    let bw = tw + pad * 2.0;
    let bh = lh * 2.0 + 6.0 + pad * 2.0;
    let mut bx = anchor.x + 10.0;
    let mut by = anchor.y - bh / 2.0;
    if bx + bw > r.right() - 2.0 {
        bx = (anchor.x - bw - 10.0).max(r.left() + 2.0);
    }
    if by < r.top() + 2.0 {
        by = r.top() + 2.0;
    }
    if by + bh > r.bottom() - 2.0 {
        by = r.bottom() - bh - 2.0;
    }
    let tk = crate::theme::tokens(dark);
    c.rrect(Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh)), R_MD, tk.menu_bg, Stroke::new(1.0, tk.control_border));
    c.text(
        Pos2::new(bx + pad, by + pad),
        Align2::LEFT_TOP,
        line1,
        tf,
        tk.fg,
    );
    c.text(
        Pos2::new(bx + pad, by + pad + lh + 3.0),
        Align2::LEFT_TOP,
        line2,
        tf,
        tk.fg_dim,
    );
}

/// `_apply_scope_banner`.
fn scope_banner(ui: &mut egui::Ui, tk: &Tokens, b: &(bool, String, String)) {
    let (scoped, badge, detail) = b;
    let at = ui.cursor().min;
    let w = ui.available_width();
    let h = crate::corridor::scope_banner_at(ui, tk, at, w, *scoped, badge, detail);
    ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
}

/// The part of a chart that is shown.
#[derive(Clone, Copy, Default)]
pub struct PlotZoom {
    /// `None`: the usual view.
    pub view: Option<hist::View>,
    /// Where a drag began: the pointer, and the view.
    drag: Option<(f32, hist::View)>,
}

/// The side of a button of [`zoom_buttons`].
fn zoom_button_w(px: f32) -> f32 {
    crate::app::icon_px(16.0, px) + 10.0
}

/// The width of [`zoom_buttons`].
pub fn zoom_buttons_w(px: f32) -> f32 {
    3.0 * zoom_button_w(px) + 4.0
}

/// `_PlotZoomButtons`: out, in and fit, from `at` on. The icons have no frame
/// until the pointer is on them, so that the chart stays what one sees.
pub fn zoom_buttons(ui: &mut egui::Ui, tk: &Tokens, px: f32, at: Pos2, m: Option<&hist::ZoomAxis>, zoom: &mut PlotZoom, name: &str) {
    use crate::icons_gen::{IC_FIT, IC_ZIN, IC_ZOUT};
    let (can_in, can_out) = m.map_or((false, false), |m| m.can_zoom());
    let w = zoom_button_w(px);
    let id = ui.scope_id().with(("plot_zoom", name));
    // In the middle of the row.
    let top = at.y + ((control_h(px) - w) / 2.0).round();
    for (i, (icon, data, tip, on)) in [
        ("zout", IC_ZOUT, "Zoom out  (Ctrl+wheel)", can_out),
        ("zin", IC_ZIN, "Zoom in  (Ctrl+wheel). Drag the chart to move along it.", can_in),
        ("fit", IC_FIT, "Show all of it  (double-click the chart)", zoom.view.is_some()),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::from_min_size(Pos2::new(at.x + i as f32 * (w + 2.0), top), Vec2::splat(w));
        crate::win::mark(ui.ctx(), &format!("{name}/{icon}"), r);
        let resp = ui.interact(r, id.with(icon), if on { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tip));
        let hot = on && resp.hovered();
        if hot {
            let fill = if resp.is_pointer_button_down_on() { tk.pressed } else { tk.hover };
            ui.painter().rect_filled(r, R_MD, fill);
        }
        if resp.has_focus() {
            crate::notebook_dialog::focus_ring(ui.painter(), tk, r, R_MD);
        }
        let ink = if !on { tk.tb_disabled } else if hot { tk.fg } else { tk.fg_dim };
        let size = Vec2::splat(w - 10.0);
        crate::icons::ic(icon, data, ink, size.x).paint_at(ui, Rect::from_center_size(r.center(), size));
        if !resp.on_hover_text(tip).clicked() {
            continue;
        }
        zoom.drag = None;
        zoom.view = m.filter(|_| icon != "fit").and_then(|m| m.zoomed(0.5, if icon == "zin" { hist::ZOOM_CLICK } else { 1.0 / hist::ZOOM_CLICK }));
        ui.ctx().request_repaint();
    }
}

impl PlotZoom {
    /// The page around a chart can be dragged while there is nothing to move.
    fn sense(&self) -> Sense {
        if self.view.is_some() {
            Sense::click_and_drag()
        } else {
            Sense::click()
        }
    }

    /// `_ZoomPlot`: Ctrl+wheel or a pinch zooms at the pointer; a drag or
    /// Shift+wheel moves the view, a double-click (where it is one for
    /// `fit`) shows all again. `plot` is where the axis `m` is.
    fn follow(&mut self, ui: &egui::Ui, resp: &egui::Response, plot: Rect, m: &hist::ZoomAxis, fit: bool) {
        let before = self.view;
        let part = |dx: f32| f64::from(dx / plot.width().max(1.0));
        if resp.contains_pointer() {
            let (factor, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if let Some(p) = resp.hover_pos().filter(|_| factor != 1.0) {
                self.view = m.zoomed(part(p.x - plot.left()), f64::from(factor));
            } else if let Some(v) = self.view.filter(|_| scroll.x.abs() > scroll.y.abs()) {
                self.view = Some(m.panned(v, part(-scroll.x)));
                ui.input_mut(|i| i.smooth_scroll_delta.x = 0.0);
            }
        }
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            self.drag = from.map(|p| p.x).zip(self.view);
        }
        if let (true, Some((from, v)), Some(p)) = (resp.dragged(), self.drag, resp.interact_pointer_pos()) {
            self.view = Some(m.panned(v, part(from - p.x)));
        } else {
            self.drag = None;
        }
        if fit && resp.double_clicked() {
            *self = PlotZoom::default();
        }
        if self.view != before {
            ui.ctx().request_repaint();
        }
    }
}

/// An interactive `_HistogramWidget` at `r`: paints `m` and tracks the
/// hovered bar in `hover` (`mouseMoveEvent` / `leaveEvent`).
#[allow(clippy::too_many_arguments)]
pub fn hist_widget(
    ui: &mut egui::Ui,
    r: Rect,
    id: egui::Id,
    empty: bool,
    m: Option<&hist::HistModel>,
    base: Color32,
    dark: bool,
    ts: &str,
    y_time: bool,
    hover: &mut Option<usize>,
    zoom: &mut PlotZoom,
) {
    let resp = ui.interact(r, id, zoom.sense());
    let ctx = ui.ctx().clone();
    let (slots, plot) = {
        let mut c = EguiCanvas {
            p: ui.painter_at(r),
            ctx: &ctx,
            k: crate::fonts::px(ui) / crate::app::UI_FONT_PX,
        };
        paint_hist_model(&mut c, r, empty, m, base, dark, ts, y_time, *hover)
    };
    if let Some(m) = m.filter(|_| plot.is_positive()) {
        zoom.follow(ui, &resp, plot, &m.zoom, true);
        if zoom.view.is_some() && resp.contains_pointer() {
            ui.ctx().set_cursor_icon(if zoom.drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
    }
    let idx = resp.hover_pos().filter(|_| zoom.drag.is_none()).and_then(|p| {
        slots
            .iter()
            .position(|s| p.y >= s.top && p.y <= s.bottom && p.x >= s.x && p.x <= s.x + s.w)
    });
    if idx != *hover {
        *hover = idx;
        ui.ctx().request_repaint();
    }
}

/// `_HistogramWidget.paintEvent`: the model (built on an 820×240 frame)
/// rescaled into `r`. Returns the bar hit slots, and where the bars are.
#[allow(clippy::too_many_arguments)]
fn paint_hist_model(
    c: &mut dyn Canvas,
    r: Rect,
    empty: bool,
    m: Option<&hist::HistModel>,
    base: Color32,
    dark: bool,
    ts: &str,
    y_time: bool,
    hover: Option<usize>,
) -> (Vec<HitSlot>, Rect) {
    let (sf, tf) = text_sizes(c);
    let Look { bg, grid, txt, axis: axln, accent, band } = look(dark);
    c.rrect(r, R_MD, bg, Stroke::new(1.0, grid));
    if empty {
        c.text(
            r.center(),
            Align2::CENTER_CENTER,
            "No data in selected range",
            tf + 1.0,
            txt,
        );
        return (vec![], Rect::NOTHING);
    }
    let Some(m) = m else { return (vec![], Rect::NOTHING) };
    let (w, h) = (r.width(), r.height());
    let (l, t) = (r.left(), r.top());
    let ml = m.y_ticks.iter().map(|t| c.text_width(&t.1, sf)).fold(20.0f32, f32::max).round() + 18.0;
    let (mt, mb) = (sf + 24.0, sf + 20.0);
    let mr = ["min", "avg", "p5", "p50", "p95", "max"]
        .iter()
        .map(|s| c.text_width(s, sf))
        .fold(0.0f32, f32::max)
        .round()
        + 10.0;
    let mr = m.cdf_ticks.iter().map(|t| c.text_width(&t.1, sf)).fold(mr, f32::max).round() + 14.0;
    let pw = w - ml - mr;
    let ph = h - mt - mb;
    let scale = pw / (m.plot_w.max(1) as f32);
    let ph_k = ph / m.plot_h.max(1) as f32;
    let vy = |gy: i64| t + ((mt + (gy - m.margin_top) as f32 * ph_k) as i64) as f32;
    let vx = |gx: i64| l + ((ml + (gx - m.margin_left) as f32 * scale) as i64) as f32;
    // As much of the caption as there is room for.
    let mut caption = m.caption.as_str();
    while c.text_width(caption, sf) > w - ml - 10.0 {
        let Some(end) = caption.rfind(" · ") else { break };
        caption = &caption[..end];
    }
    c.text(
        Pos2::new(l + ml, t + 9.0 + sf / 2.0),
        Align2::LEFT_CENTER,
        caption,
        sf,
        txt,
    );
    for (gy, _) in &m.y_ticks {
        let y = vy(*gy);
        c.line(
            Pos2::new(l + ml, y),
            Pos2::new(l + ml + pw, y),
            Stroke::new(1.0, grid),
            Dash::Dot,
        );
    }
    c.line(
        Pos2::new(l + ml, t + mt),
        Pos2::new(l + ml, t + mt + ph),
        Stroke::new(1.0, axln),
        Dash::Solid,
    );
    c.line(
        Pos2::new(l + ml, t + mt + ph),
        Pos2::new(l + ml + pw, t + mt + ph),
        Stroke::new(1.0, axln),
        Dash::Solid,
    );
    c.line(
        Pos2::new(l + ml + pw, t + mt),
        Pos2::new(l + ml + pw, t + mt + ph),
        Stroke::new(1.0, axln),
        Dash::Dash,
    );
    let ys: Vec<f32> = m.y_ticks.iter().map(|t| vy(t.0)).collect();
    for ((gy, lbl), _) in m.y_ticks.iter().zip(with_room(&ys, sf + 1.0)).filter(|t| t.1) {
        c.text(
            Pos2::new(l + ml - 8.0, vy(*gy)),
            Align2::RIGHT_CENTER,
            lbl,
            sf,
            txt,
        );
    }
    let ys: Vec<f32> = m.cdf_ticks.iter().map(|t| vy(t.0)).collect();
    for ((gy, lbl), _) in m.cdf_ticks.iter().zip(with_room(&ys, sf + 1.0)).filter(|t| t.1) {
        c.text(
            Pos2::new(l + ml + pw + 8.0, vy(*gy)),
            Align2::LEFT_CENTER,
            lbl,
            sf,
            txt,
        );
    }
    // Labels that would touch the one before are left out.
    let mut used = f32::MIN;
    for (gx, lbl) in &m.x_ticks {
        let half = c.text_width(lbl, sf) / 2.0;
        if vx(*gx) - half < used + 6.0 {
            continue;
        }
        used = vx(*gx) + half;
        c.text(
            Pos2::new(vx(*gx), t + mt + ph + 6.0),
            Align2::CENTER_TOP,
            lbl,
            sf,
            txt,
        );
    }
    if let Some((b0, b1)) = m.sigma_band {
        let (x0, x1) = (vx(b0), vx(b1));
        c.rect(
            Rect::from_min_size(Pos2::new(x0, t + mt), Vec2::new((x1 - x0).max(1.0), ph)),
            band,
        );
    }
    let mut slots = vec![];
    for (i, b) in m.bars.iter().enumerate() {
        let x = vx(b.x);
        let y = vy(b.y);
        let bh = ((b.h as f32 * ph_k) as i64) as f32;
        let bw = ((b.w as f32 * scale) as i64).max(1) as f32;
        slots.push(HitSlot {
            x,
            w: bw,
            top: t + mt,
            bottom: t + mt + ph,
            bar_top: y,
        });
        let hovered = hover == Some(i);
        let a = match (b.kind == "regular", hovered) {
            (true, true) => 255,
            (true, false) => 180,
            (false, true) => 170,
            (false, false) => 100,
        };
        c.rect(
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(bw, bh)),
            with_alpha(base, a),
        );
    }
    if m.cdf_points.len() > 1 {
        let pts: Vec<Pos2> = m
            .cdf_points
            .iter()
            .map(|(gx, gy)| Pos2::new(vx(*gx), vy(*gy)))
            .collect();
        c.polyline(&pts, Stroke::new(1.5, accent));
    }
    // Names that would touch stand below each other.
    let mut names: Vec<Rect> = vec![];
    for (gx, lbl, col) in &m.ref_lines {
        let x = vx(*gx);
        let nw = c.text_width(lbl, sf) + 2.0;
        // Before its line where there is no room behind it.
        let nx = if x + 4.0 + nw > l + ml + pw { x - 4.0 - nw } else { x + 4.0 };
        let mut name = Rect::from_min_size(Pos2::new(nx, t + mt + 3.0), Vec2::new(nw, sf));
        while names.iter().any(|n| n.intersects(name)) {
            name = name.translate(Vec2::new(0.0, sf + 3.0));
        }
        names.push(name);
        c.rrect(name.expand2(Vec2::new(2.0, 1.5)), 3.0, with_alpha(bg, 200), Stroke::NONE);
        let col = ref_color(*col, bg);
        c.line(
            Pos2::new(x, t + mt),
            Pos2::new(x, t + mt + ph),
            Stroke::new(1.5, col),
            Dash::Dash,
        );
        c.text(
            name.left_bottom(),
            Align2::LEFT_BOTTOM,
            lbl,
            sf,
            col,
        );
    }
    if let Some(i) = hover.filter(|&i| i < m.bars.len() && i < slots.len()) {
        let (l1, l2) = hist::bar_tip_lines(&m.bars[i], m.n, ts, y_time, m.bin_decimals);
        let s = &slots[i];
        tip_box(
            c,
            Pos2::new(s.x + (s.w / 2.0).floor(), s.bar_top),
            r,
            &l1,
            &l2,
            dark,
        );
    }
    (slots, Rect::from_min_size(Pos2::new(l + ml, t + mt), Vec2::new(pw, ph)))
}

/// Which of the labels at `ys` have `gap` for themselves: the first and the
/// last, then those between them that fit.
fn with_room(ys: &[f32], gap: f32) -> Vec<bool> {
    let mut show = vec![false; ys.len()];
    let n = ys.len();
    for i in [0, n.saturating_sub(1)].into_iter().chain(0..n) {
        if i < n && !show[i] && !(0..n).any(|k| show[k] && (ys[k] - ys[i]).abs() < gap) {
            show[i] = true;
        }
    }
    show
}

/// Moves the names at `ys` apart, so that each has `gap` for itself and none
/// is below `bottom`.
fn spread(ys: &mut [f32], gap: f32, bottom: f32) {
    let mut order: Vec<usize> = (0..ys.len()).collect();
    order.sort_by(|a, b| ys[*a].total_cmp(&ys[*b]));
    for w in order.windows(2) {
        ys[w[1]] = ys[w[1]].max(ys[w[0]] + gap);
    }
    let mut room = bottom;
    for i in order.into_iter().rev() {
        ys[i] = ys[i].min(room);
        room = ys[i] - gap;
    }
}

// ------------------------------------------------------------------ canvas

#[derive(Clone, Copy, PartialEq)]
enum Dash {
    Solid,
    /// Qt `DotLine`: 1 on, 2 off (in pen widths).
    Dot,
    /// Qt `DashLine`: 4 on, 2 off (in pen widths).
    Dash,
}

trait Canvas {
    fn rect(&mut self, r: Rect, fill: Color32);
    fn rrect(&mut self, r: Rect, radius: f32, fill: Color32, stroke: Stroke);
    fn line(&mut self, a: Pos2, b: Pos2, s: Stroke, dash: Dash);
    fn circle(&mut self, c: Pos2, r: f32, fill: Color32);
    fn polyline(&mut self, pts: &[Pos2], s: Stroke);
    fn text(&mut self, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32);
    fn text_width(&self, text: &str, size: f32) -> f32;
    /// So many times its usual size is the text; 1 in exported pictures.
    fn text_scale(&self) -> f32 {
        1.0
    }
    /// A line whose alpha fades 0 → `peak` → 0 along its length.
    fn grad_line(&mut self, a: Pos2, b: Pos2, color: Color32, peak: u8);
}

fn dash_pattern(dash: Dash, width: f32) -> Option<(f32, f32)> {
    match dash {
        Dash::Solid => None,
        Dash::Dot => Some((width.max(1.0), 2.0 * width.max(1.0))),
        Dash::Dash => Some((4.0 * width.max(1.0), 2.0 * width.max(1.0))),
    }
}

struct EguiCanvas<'a> {
    p: egui::Painter,
    ctx: &'a egui::Context,
    k: f32,
}

/// The sizes of the small text of a plot and of its notes.
fn text_sizes(c: &dyn Canvas) -> (f32, f32) {
    let k = c.text_scale();
    ((SF * k).round(), (TF * k).round())
}

impl Canvas for EguiCanvas<'_> {
    fn text_scale(&self) -> f32 {
        self.k
    }
    fn rect(&mut self, r: Rect, fill: Color32) {
        self.p.rect_filled(r, 0.0, fill);
    }
    fn rrect(&mut self, r: Rect, radius: f32, fill: Color32, stroke: Stroke) {
        self.p
            .rect(r, radius, fill, stroke, egui::StrokeKind::Inside);
    }
    fn line(&mut self, a: Pos2, b: Pos2, s: Stroke, dash: Dash) {
        let (a, b) = (snap(a, s.width), snap(b, s.width));
        match dash_pattern(dash, s.width) {
            None => {
                self.p.line_segment([a, b], s);
            }
            Some((on, off)) => {
                self.p.extend(egui::Shape::dashed_line(&[a, b], s, on, off));
            }
        }
    }
    fn circle(&mut self, c: Pos2, r: f32, fill: Color32) {
        self.p.circle_filled(c, r, fill);
    }
    fn polyline(&mut self, pts: &[Pos2], s: Stroke) {
        self.p.add(egui::Shape::line(pts.to_vec(), s));
    }
    fn text(&mut self, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
        self.p
            .text(pos, align, text, FontId::proportional(size), color);
    }
    fn text_width(&self, text: &str, size: f32) -> f32 {
        self.ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE)
                .size()
                .x
        })
    }
    fn grad_line(&mut self, a: Pos2, b: Pos2, color: Color32, peak: u8) {
        let n = 24;
        for i in 0..n {
            let t0 = i as f32 / n as f32;
            let t1 = (i + 1) as f32 / n as f32;
            let tm = (t0 + t1) / 2.0;
            let alpha = (peak as f32 * (1.0 - (tm - 0.5).abs() * 2.0)).round() as u8;
            let p0 = snap(a + (b - a) * t0, 1.0);
            let p1 = snap(a + (b - a) * t1, 1.0);
            self.p
                .line_segment([p0, p1], Stroke::new(1.0, with_alpha(color, alpha)));
        }
    }
}

/// Centre 1-px strokes on pixels (Qt draws integer-coordinate lines crisp).
fn snap(p: Pos2, w: f32) -> Pos2 {
    if (w.round() as i32) % 2 == 1 {
        Pos2::new(p.x.floor() + 0.5, p.y.floor() + 0.5)
    } else {
        p
    }
}

struct SvgCanvas<'a> {
    ctx: &'a egui::Context,
    out: String,
}

fn svg_color(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn svg_alpha(c: Color32) -> f32 {
    c.a() as f32 / 255.0
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Canvas for SvgCanvas<'_> {
    fn rect(&mut self, r: Rect, fill: Color32) {
        let c = fill.to_srgba_unmultiplied();
        let col = Color32::from_rgb(c[0], c[1], c[2]);
        self.out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\" fill-opacity=\"{:.3}\"/>\n",
            r.left(),
            r.top(),
            r.width(),
            r.height(),
            svg_color(col),
            c[3] as f32 / 255.0
        ));
    }
    fn rrect(&mut self, r: Rect, radius: f32, fill: Color32, stroke: Stroke) {
        let c = fill.to_srgba_unmultiplied();
        self.out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius}\" fill=\"{}\" fill-opacity=\"{:.3}\" stroke=\"{}\" stroke-width=\"{}\"/>\n",
            r.left(),
            r.top(),
            r.width(),
            r.height(),
            svg_color(Color32::from_rgb(c[0], c[1], c[2])),
            c[3] as f32 / 255.0,
            svg_color(stroke.color),
            stroke.width
        ));
    }
    fn line(&mut self, a: Pos2, b: Pos2, s: Stroke, dash: Dash) {
        let da = match dash_pattern(dash, s.width) {
            Some((on, off)) => format!(" stroke-dasharray=\"{on} {off}\""),
            None => String::new(),
        };
        self.out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-opacity=\"{:.3}\" stroke-width=\"{}\"{da}/>\n",
            a.x,
            a.y,
            b.x,
            b.y,
            svg_color(s.color),
            svg_alpha(s.color),
            s.width
        ));
    }
    fn circle(&mut self, c: Pos2, r: f32, fill: Color32) {
        let u = fill.to_srgba_unmultiplied();
        self.out.push_str(&format!(
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r}\" fill=\"{}\" fill-opacity=\"{:.3}\"/>\n",
            c.x,
            c.y,
            svg_color(Color32::from_rgb(u[0], u[1], u[2])),
            u[3] as f32 / 255.0
        ));
    }
    fn polyline(&mut self, pts: &[Pos2], s: Stroke) {
        let pts: Vec<String> = pts
            .iter()
            .map(|p| format!("{:.1},{:.1}", p.x, p.y))
            .collect();
        self.out.push_str(&format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>\n",
            pts.join(" "),
            svg_color(s.color),
            s.width
        ));
    }
    fn text(&mut self, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
        let anchor = match align.x() {
            egui::Align::Min => "start",
            egui::Align::Center => "middle",
            egui::Align::Max => "end",
        };
        let (dy, base) = match align.y() {
            egui::Align::Min => (size * 0.85, "auto"),
            egui::Align::Center => (size * 0.35, "auto"),
            egui::Align::Max => (-size * 0.2, "auto"),
        };
        self.out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{size}\" fill=\"{}\" text-anchor=\"{anchor}\" dominant-baseline=\"{base}\">{}</text>\n",
            pos.x,
            pos.y + dy,
            svg_color(color),
            xml_escape(text)
        ));
    }
    fn text_width(&self, text: &str, size: f32) -> f32 {
        self.ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE)
                .size()
                .x
        })
    }
    fn grad_line(&mut self, a: Pos2, b: Pos2, color: Color32, peak: u8) {
        self.line(a, b, Stroke::new(1.0, with_alpha(color, peak)), Dash::Solid);
    }
}
