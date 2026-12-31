//! The status bar's Trace Health pill and the window behind it
//! (`_refresh_trace_health`, `_TraceHealthDetailDialog`).
use egui::{Align, Color32, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::Value;

use crate::app::BtfApp;
use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, semi};
use crate::theme::{readable_on, Tokens};
use btf_core::trace_health as th;

/// The result for one trace and scope, with times of so many decimals.
#[derive(Default)]
pub(crate) struct Health {
    key: Option<(u64, Option<(i64, i64)>, usize)>,
    result: Value,
    /// The trace's first quality warning, for the task inspector.
    warning: Option<(u64, String)>,
}

fn status_color(status: &str, tk: &Tokens) -> Color32 {
    match status {
        th::STATUS_PASS => tk.sem_ok,
        th::STATUS_CAUTION => tk.sem_warn,
        th::STATUS_INSUFFICIENT => tk.sem_err,
        _ => tk.fg_dim,
    }
}

impl BtfApp {
    pub(crate) fn trace_health(&mut self) -> &Value {
        let decimals = self.cfg.time_decimals;
        if let Some((trace, scope, _)) = self.stats_scope() {
            let key = Some((trace.uid(), scope, decimals));
            if self.health.key != key {
                let fmt = |ns: i64| btf_core::timefmt::format_time(ns as f64, &trace.time_scale, decimals);
                let result = th::build_trace_health_result(Some(&trace), scope.map(|s| s.0), scope.map(|s| s.1), Some(&fmt));
                self.health = Health { key, result, warning: self.health.warning.take() };
            }
        }
        &self.health.result
    }

    /// `task_inspector_line`: the selected task and the first quality warning.
    pub(crate) fn task_inspector_line(&mut self) -> String {
        let Some(d) = self.tabs.get(self.active).map(|t| &t.doc) else { return "No task selected".into() };
        let key = d.trace.uid();
        if self.health.warning.as_ref().is_none_or(|w| w.0 != key) {
            let all = th::collect_trace_quality_warnings(&d.trace);
            let first = all.iter().map(|w| w.trim()).find(|w| !w.is_empty()).unwrap_or_default();
            self.health.warning = Some((key, first.chars().take(96).collect()));
        }
        let mut s = d.locked_task.as_ref().map_or("No task selected".into(), |mk| format!("Task {}", d.trace.task_label(mk)));
        if let Some((_, w)) = self.health.warning.as_ref().filter(|w| !w.1.is_empty()) {
            s += &format!(" · {w}");
        }
        s
    }

    /// The text size of the status bar.
    fn pill_px(&self) -> f32 {
        (self.ui_font_px() * 0.94).round()
    }

    fn health_pill_text(&mut self) -> String {
        let r = self.trace_health();
        let n = r["issue_count"].as_i64().unwrap_or(0);
        th::trace_health_status_label(r["status"].as_str().unwrap_or_default()).to_string() + &if n > 0 { format!(" · {n}") } else { String::new() }
    }

    pub(crate) fn health_pill_w(&mut self, ui: &Ui) -> f32 {
        let text = self.health_pill_text();
        adv(ui, &text, &semi(self.pill_px())).ceil() + 36.0
    }

    /// The pill; true when it is pressed.
    pub(crate) fn health_pill(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let tk = self.tokens();
        let text = self.health_pill_text();
        let px = self.pill_px();
        let r = self.trace_health();
        let status = r["status"].as_str().unwrap_or_default().to_string();
        let tip = format!("{} — click for detail", th::trace_health_summary(Some(r)));
        let col = status_color(&status, &tk);
        let f = semi(px);
        let resp = ui.interact(rect, ui.scope_id().with("status_health"), Sense::click());
        let bg = tk.wash(col);
        ui.painter().rect(rect, rect.height() / 2.0, if resp.hovered() { tk.wash_border(col) } else { bg }, Stroke::new(1.0, tk.wash_border(col)), StrokeKind::Inside);
        ui.painter().circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 4.0, col);
        qt_text(ui, ui.painter(), rect.left() + 24.0, rect, Align::Min, &text, f, readable_on(bg, tk.fg, 4.5));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
    }
}

/// Draws the window; false when it was closed.
pub(crate) fn show(ctx: &egui::Context, r: &Value, tk: &Tokens, base: f32) -> bool {
    let mut open = true;
    let status = r["status"].as_str().unwrap_or_default();
    let dim = |s: String| RichText::new(s).size(base).color(tk.fg_dim);
    let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    crate::win::dialog(ctx, Id::unique("trace_health_dialog"), "Trace Health", &mut open, 460.0, None, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(th::trace_health_status_label(status)).font(semi((base * 1.25).round())).color(status_color(status, tk)));
            ui.label(dim(format!("· {} structural issue(s)", r["issue_count"].as_i64().unwrap_or(0))));
        });
        ui.add_space(6.0);
        ui.label(dim("Structural checks on the parsed event model, independent of AI and of “Trace Health (TICK)”. Passing means the statistics below rest on a consistent event stream — not that the system is healthy.".into()));
        let checks = r["checks"].as_array().cloned().unwrap_or_default();
        if checks.is_empty() {
            ui.add_space(10.0);
            ui.label(dim("No structural issues detected in the analysed range.".into()));
        } else {
            ui.add_space(8.0);
            crate::notebook_dialog::qt_scroll(ui, |ui, look| egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| { ui.set_style(look);
                for (i, c) in checks.iter().enumerate() {
                    if i > 0 {
                        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top() + 0.5, Stroke::new(1.0, tk.sep));
                    }
                    ui.add_space(10.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), Sense::hover());
                        let col = match c["severity"].as_str() {
                            Some("warning") => tk.sem_warn,
                            Some("error") => tk.sem_err,
                            _ => tk.fg_dim,
                        };
                        ui.painter().circle_filled(dot.center(), 4.0, col);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(c["summary"].as_str().unwrap_or_default()).size(base).color(tk.fg));
                            if let Some(t) = range_text(&c["affected_range"]) {
                                ui.label(dim(format!("Range: {t}")));
                            }
                            let limits = list(&c["metric_limitations"]);
                            if !limits.is_empty() {
                                ui.label(dim(format!("Limited: {limits}")));
                            }
                        });
                    });
                    ui.add_space(10.0);
                }
            }));
        }
        let missing = th::metric_availability_lines(r);
        if !missing.is_empty() {
            ui.add_space(8.0);
            ui.label(dim(format!("Not fully available:\n{}", missing.join("\n"))));
        }
        ui.add_space(4.0);
        let end = Rect::from_min_size(ui.cursor().min, Vec2::ZERO);
        ui.expand_to_include_rect(end);
    });
    open
}

/// `_fmt_range`
fn range_text(r: &Value) -> Option<String> {
    let get = |a: &str, b: &str| {
        let v = if r[a].is_null() { &r[b] } else { &r[a] };
        (!v.is_null()).then(|| v.as_str().map_or_else(|| v.to_string(), String::from))
    };
    Some(format!("{} – {}", get("lo", "start")?, get("hi", "end")?))
}
