//! The command palette, Ctrl+K (`_CommandPaletteDialog`, `COMMAND_PALETTE_*`
//! and `command_palette_rank` of config.py).
use std::collections::HashMap;

use btf_core::ai::pyjson::{Opts, dumps};
use egui::{Align, Color32, Context, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde_json::{Map, Value, json};

use crate::app::{BtfApp, RightTab};
use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, placeholder_color, qt_fm_row, qt_scroll_bars, qt_scroll_style, reg};
use crate::theme::Tokens;

/// What must be open before an action can run.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Nothing,
    Trace,
    TwoTraces,
    Cursors,
}

impl Needs {
    fn reason(self) -> &'static str {
        match self {
            Needs::Nothing => "",
            Needs::Trace => "Open a trace first",
            Needs::TwoTraces => "Open at least two traces",
            Needs::Cursors => "Place at least two cursors (C1–Cn)",
        }
    }
}

struct Action {
    id: &'static str,
    label: &'static str,
    shortcut: &'static str,
    synonyms: &'static [&'static str],
    needs: Needs,
}

const fn action(id: &'static str, label: &'static str, shortcut: &'static str, synonyms: &'static [&'static str], needs: Needs) -> Action {
    Action { id, label, shortcut, synonyms, needs }
}

#[rustfmt::skip]
const ACTIONS: &[Action] = &[
    action("analysis", "Analysis Findings", "", &["findings", "inbox", "triage"], Needs::Trace),
    action("notebook", "Investigation Notebook", "", &["investigation", "bookmarks", "evidence chain", "case notes"], Needs::Trace),
    action("statistics", "Statistics", "", &["stats", "metrics"], Needs::Trace),
    action("find", "Find", "Ctrl+F", &["search", "locate"], Needs::Trace),
    action("marks", "Marks", "Ctrl+B", &["bookmarks", "annotations", "notes", "measurements"], Needs::Trace),
    action("ai", "AI Assistant", "", &["assistant", "chat", "llm"], Needs::Trace),
    action("compare", "Trace Compare", "", &["diff", "regression"], Needs::TwoTraces),
    action("heatmap", "Migration & Corridor Inspector", "", &["migration", "corridor", "heatmap"], Needs::Trace),
    action("focus", "Focus Mode", "", &["zen", "distraction-free", "fullscreen", "hide panels"], Needs::Trace),
    action("settings", "Settings", "Ctrl+,", &["preferences", "options", "config"], Needs::Nothing),
    action("theme-editor", "Theme Editor", "", &["colors", "colours", "dark", "light", "kde", "plasma", "breeze"], Needs::Nothing),
    action("limit-scope", "Limit to C1–Cn", "", &["scope", "c1", "c2"], Needs::Cursors),
    action("fit", "Fit Trace", "Ctrl+0", &["zoom", "reset", "overview", "fit trace"], Needs::Trace),
    action("preset-triage", "Statistics preset: Triage", "", &["workspace", "health"], Needs::Trace),
    action("preset-latency", "Statistics preset: Latency", "", &["workspace", "timing", "response"], Needs::Trace),
    action("preset-smp", "Statistics preset: SMP", "", &["workspace", "multicore", "cores"], Needs::Trace),
];

/// `COMMAND_PALETTE_RECENT_MAX`
const RECENT_MAX: usize = 8;
const SECTION: &str = "stats-section:";

/// `WORKSPACE_PRESETS`: the Statistics sections a preset opens.
fn preset(id: &str) -> &'static [&'static str] {
    match id {
        "preset-triage" => &["health", "task_health", "anomalies", "worst", "patterns"],
        "preset-latency" => &["response", "exec", "dispatch", "irq_latency", "block", "period", "jitter", "activation", "ready_gap", "crit_path"],
        "preset-smp" => &["cores", "migrations", "core_pairs", "affinity", "task_core", "core_time"],
        _ => &[],
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    label: String,
    shortcut: &'static str,
    /// Why it cannot run now.
    blocked: Option<String>,
}

/// `_command_palette_norm`: letters, digits and `_` only.
fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect()
}

/// `command_palette_match` and `_command_palette_match_score`; None is no
/// match. `q` is in lower case and not empty.
fn score(q: &str, id: &str, label: &str, synonyms: &[&str]) -> Option<i32> {
    let (id, label, qn) = (id.to_lowercase(), label.to_lowercase(), norm(q));
    let own = |f: &dyn Fn(&str) -> bool| f(&id) || f(&label);
    let other = |f: &dyn Fn(&str) -> bool| synonyms.iter().any(|s| f(s));
    let loose = |s: &str| norm(s).contains(&qn);
    Some(if own(&|s| s == q) {
        100
    } else if other(&|s| s == q) {
        90
    } else if own(&|s| s.starts_with(q)) {
        80
    } else if other(&|s| s.starts_with(q)) {
        70
    } else if own(&|s| s.contains(q)) {
        50
    } else if other(&|s| s.contains(q)) {
        40
    } else if !qn.is_empty() && loose(&label) {
        30
    } else if qn.is_empty() || own(&loose) || other(&loose) {
        10
    } else {
        return None;
    })
}

/// `command_palette_rank`: the lines for a query. Without one, what was used
/// last comes first, then what is used most. The Statistics sections are only
/// found by typing.
fn rank(query: &str, recent: &[String], used: &HashMap<String, i64>, blocked: &dyn Fn(Needs) -> bool) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    let line = |id: String, label: String, shortcut, needs: Needs| Entry { id, label, shortcut, blocked: blocked(needs).then(|| needs.reason().into()) };
    let mut rows: Vec<(i32, Entry)> = ACTIONS
        .iter()
        .filter_map(|a| Some((if q.is_empty() { 0 } else { score(&q, a.id, a.label, a.synonyms)? }, line(a.id.into(), a.label.into(), a.shortcut, a.needs))))
        .collect();
    if !q.is_empty() {
        rows.extend(crate::stats_catalog::SECTIONS.iter().filter_map(|sid| {
            let (id, label) = (format!("{SECTION}{sid}"), format!("Stats: {}", crate::stats_catalog::title(sid)));
            Some((score(&q, &id, &label, &[])?, line(id, label, "", Needs::Trace)))
        }));
    }
    // The order they are listed in decides between equals: the sort is stable.
    let place = |e: &Entry| recent.iter().rposition(|r| *r == e.id).unwrap_or(usize::MAX);
    let count = |e: &Entry| used.get(&e.id).copied().unwrap_or(0);
    if q.is_empty() {
        rows.sort_by_key(|(_, e)| (place(e), if place(e) == usize::MAX { -count(e).max(0) } else { 0 }));
    } else {
        rows.sort_by_key(|(s, e)| (-s, place(e), -count(e)));
    }
    rows.into_iter().map(|(_, e)| e).collect()
}

pub(crate) struct Palette {
    query: String,
    /// Just opened: the keys go to the search field.
    fresh: bool,
    rows: Vec<Entry>,
    current: usize,
    /// Scroll to the current line.
    follow: bool,
    /// The reason of a line that cannot run, shown since then.
    tip: Option<f64>,
}

fn window_id() -> Id {
    Id::unique("command_palette")
}

fn edit_id() -> Id {
    window_id().with("edit")
}

impl BtfApp {
    fn palette_recent(&self) -> Vec<String> {
        let saved: Vec<Value> = serde_json::from_str(&self.rc.get("palette", "recent_json")).unwrap_or_default();
        let mut out: Vec<String> = vec![];
        for id in saved.iter().filter_map(Value::as_str) {
            if !id.is_empty() && !out.iter().any(|x| x == id) {
                out.push(id.into());
            }
        }
        out.truncate(RECENT_MAX);
        out
    }

    /// How often each action was used, in the order they were saved.
    fn palette_used(&self) -> Map<String, Value> {
        let saved: Map<String, Value> = serde_json::from_str(&self.rc.get("palette", "frequent_json")).unwrap_or_default();
        let int = |v: &Value| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_bool().map(i64::from)).or_else(|| v.as_str()?.trim().parse().ok());
        saved.iter().filter_map(|(k, v)| Some((k.clone(), json!(int(v)?)))).collect()
    }

    /// `_palette_bump_usage`
    fn palette_bump(&mut self, id: &str) {
        let mut recent = self.palette_recent();
        recent.retain(|x| x != id);
        recent.insert(0, id.into());
        recent.truncate(RECENT_MAX);
        let mut used = self.palette_used();
        let n = used.get(id).and_then(Value::as_i64).unwrap_or(0) + 1;
        used.insert(id.into(), json!(n));
        let text = |v: Value| dumps(&v, Opts { compact: false, indent: None, ensure_ascii: true });
        self.rc.set("palette", "recent_json", text(json!(recent)));
        self.rc.set("palette", "frequent_json", text(Value::Object(used)));
    }

    /// `_palette_is_available`, the other way around.
    fn palette_blocked(&self, needs: Needs) -> bool {
        match needs {
            Needs::Nothing => false,
            Needs::Trace => self.doc().is_none(),
            Needs::TwoTraces => self.tabs.len() < 2,
            Needs::Cursors => self.doc().is_none_or(|d| d.cursor_range().is_none()),
        }
    }

    fn palette_rows(&self, query: &str) -> Vec<Entry> {
        let used = self.palette_used().iter().filter_map(|(k, v)| Some((k.clone(), v.as_i64()?))).collect();
        rank(query, &self.palette_recent(), &used, &|n| self.palette_blocked(n))
    }

    /// `_open_command_palette`
    pub(crate) fn open_palette(&mut self) {
        self.palette = Some(Palette { query: String::new(), fresh: true, rows: self.palette_rows(""), current: 0, follow: false, tip: None });
    }

    pub(crate) fn palette_window(&mut self, ctx: &Context) {
        let Some(mut p) = self.palette.take() else { return };
        let tk = self.tokens();
        let base = self.ui_font_px();
        let (mut open, mut chosen) = (true, None);
        let w = crate::win::Client { id: window_id(), title: "Command palette", size: vec2(460.0, 392.0), min: vec2(240.0, 180.0), modal: true, fill: tk.win_bg };
        crate::win::client(ctx, w, &mut open, |ui, r| chosen = p.show(ui, r, &tk, base, self));
        match chosen {
            Some(id) => self.run_palette_action(ctx, &id),
            None if open => self.palette = Some(p),
            None => {}
        }
    }

    /// `_run_command_palette_action`
    fn run_palette_action(&mut self, ctx: &Context, id: &str) {
        self.palette_bump(id);
        match id {
            "analysis" => self.open_analysis(),
            "notebook" => self.open_investigation_notebook(),
            "statistics" => self.focus_stats(),
            "find" => self.focus_find(),
            "marks" => self.focus_tab(RightTab::Marks),
            "ai" if self.ai_feature_enabled() => self.focus_ai_panel(),
            "ai" => self.open_settings_at("AI"),
            "compare" => self.open_trace_compare(),
            "heatmap" => self.open_inspector("heatmap"),
            "focus" => self.toggle_focus(),
            "settings" => self.open_settings(),
            "theme-editor" => self.open_theme_editor(),
            "limit-scope" => self.limit_to_cursors = true,
            "fit" => {
                if let Some(d) = self.doc_mut() {
                    d.zoom_fit();
                }
            }
            _ => {
                if let Some(sid) = id.strip_prefix(SECTION) {
                    self.stats.scroll_to_section(sid);
                } else {
                    // `_apply_workspace_preset`: these sections and no other.
                    let ids: Vec<String> = preset(id).iter().map(|s| s.to_string()).collect();
                    self.stats.fold(&ids, true, true);
                }
                self.focus_stats();
            }
        }
        ctx.request_repaint();
    }
}

impl Palette {
    /// Draws the window's content; the action chosen, if one was.
    fn show(&mut self, ui: &mut Ui, r: Rect, tk: &Tokens, base: f32, app: &BtfApp) -> Option<String> {
        let now = ui.input(|i| i.time);
        let mut run = false;
        if crate::win::is_active(ui.ctx(), window_id()) {
            let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
            let last = self.rows.len().saturating_sub(1);
            for (k, to) in [(Key::ArrowDown, (self.current + 1).min(last)), (Key::ArrowUp, self.current.saturating_sub(1))] {
                if key(k) {
                    (self.current, self.follow, self.tip) = (to, true, None);
                }
            }
            run = key(Key::Enter);
        }
        let r = Rect::from_min_max(r.min + vec2(12.0, 12.0), r.max - vec2(12.0, 10.0));
        if self.edit(ui, Rect::from_min_size(r.min, vec2(r.width(), 34.0)), tk, base) {
            (self.rows, self.current, self.follow, self.tip) = (app.palette_rows(&self.query), 0, true, None);
        }
        let hint = Rect::from_min_max(pos2(r.left(), r.bottom() - 15.0), r.max);
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::K));
        let keys = format!("{shortcut} · Enter to run · Esc to close");
        qt_text(ui, ui.painter(), hint.left(), hint, Align::Min, &keys, reg(base), tk.fg_dim);
        let list = Rect::from_min_max(pos2(r.left(), r.top() + 42.0), pos2(r.right(), hint.top() - 7.0));
        let (clicked, at) = self.list(ui, list, tk, base);
        if let Some(i) = clicked {
            (self.current, self.tip, run) = (i, None, true);
        }
        let e = self.rows.get(self.current)?;
        let Some(why) = &e.blocked else { return run.then(|| e.id.clone()) };
        // The window stays, and says why.
        if run {
            self.tip = Some(now);
        }
        let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
        if self.tip.is_some_and(|t| now - t > 10.0 || (now > t && moved)) {
            self.tip = None;
        }
        if let (Some(_), Some(at)) = (self.tip, at) {
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), window_id().with("tip"), at).show(|ui| ui.label(why));
            ui.ctx().request_repaint_after_secs(1.0);
        }
        None
    }

    /// The `QLineEdit` with its clear button; true when the text changed.
    fn edit(&mut self, ui: &mut Ui, r: Rect, tk: &Tokens, base: f32) -> bool {
        let focused = ui.memory(|m| m.has_focus(edit_id()));
        // A window is not visible in its first frame and cannot keep them.
        self.fresh &= !focused;
        if self.fresh {
            ui.memory_mut(|m| m.request_focus(edit_id()));
        }
        let border = if focused { tk.accent_ui } else { tk.control_border };
        ui.painter().rect(r, 9.0, tk.input_bg, Stroke::new(1.0, border), StrokeKind::Inside);
        let clear = Rect::from_center_size(pos2(r.right() - 15.0, r.center().y), Vec2::splat(14.0));
        let has_clear = !self.query.is_empty();
        let right = if has_clear { clear.left() - 4.0 } else { r.right() - 13.0 };
        let line = qt_fm_row(ui, Rect::from_min_max(pos2(r.left() + 13.0, r.top() + 1.0), pos2(right, r.bottom() + 1.0)), &reg(base));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line));
        let mut changed = child
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(edit_id())
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .hint_text(RichText::new("Jump to Analysis, Statistics, AI…").size(base).color(placeholder_color(tk)))
                    .text_color(tk.fg)
                    .font(reg(base))
                    .desired_width(line.width()),
            )
            .changed();
        if has_clear {
            if crate::win::pointer(ui).is_some_and(|q| clear.expand(4.0).contains(q)) {
                ui.painter().rect_filled(clear.expand(4.0), crate::theme::R_SM, tk.hover);
            }
            crate::win::cross(ui.painter(), clear.center(), 3.6, tk.fg_dim);
            if ui.interact(clear, window_id().with("clear"), Sense::click()).on_hover_cursor(egui::CursorIcon::Default).clicked() {
                self.query.clear();
                changed = true;
                ui.memory_mut(|m| m.request_focus(edit_id()));
            }
        }
        changed
    }

    /// The lines; the one clicked, and where the current one is.
    fn list(&mut self, ui: &mut Ui, r: Rect, tk: &Tokens, base: f32) -> (Option<usize>, Option<Pos2>) {
        const H: f32 = 30.0;
        let (mut clicked, mut at) = (None, None);
        if self.rows.is_empty() {
            let line = Rect::from_min_size(r.min, vec2(r.width(), 2.0 * H));
            qt_text(ui, ui.painter(), line.center().x, line, Align::Center, "Nothing found", reg(base), tk.fg_dim);
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        qt_scroll_style(&mut child, tk);
        let out = egui::ScrollArea::vertical().id_salt(window_id()).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for (i, e) in self.rows.iter().enumerate() {
                let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::click());
                let current = i == self.current;
                if current {
                    at = Some(row.center());
                    if self.follow {
                        ui.scroll_to_rect_animation(row, None, egui::style::ScrollAnimation::none());
                    }
                }
                let fill = match (current, resp.hovered()) {
                    (true, _) => tk.selected,
                    (_, true) => tk.hover,
                    _ => Color32::TRANSPARENT,
                };
                ui.painter().rect_filled(row.shrink2(vec2(0.0, 1.0)), crate::theme::R_SM, fill);
                let inner = row.shrink2(vec2(10.0, 4.0));
                let (ink, dim) = if current { (tk.on_selected, crate::theme::mix(tk.selected, tk.on_selected, 0.75)) } else { (tk.fg, tk.fg_dim) };
                let c = if e.blocked.is_some() { dim } else { ink };
                qt_text(ui, ui.painter(), inner.left(), inner, Align::Min, &e.label, reg(base), c);
                qt_text(ui, ui.painter(), inner.right() - adv(ui, e.shortcut, &reg(base)).ceil(), inner, Align::Min, e.shortcut, reg(base), dim);
                if resp.clicked() {
                    clicked = Some(i);
                }
                let tip = match &e.blocked {
                    Some(why) => why.clone(),
                    None if e.shortcut.is_empty() => e.label.clone(),
                    None => format!("{}  ({})", e.label, e.shortcut),
                };
                resp.on_hover_text(tip);
            }
        });
        self.follow = false;
        qt_scroll_bars(ui, &out, tk);
        (clicked, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines and their order as Python's `command_palette_rank` gives them.
    #[test]
    fn ranks_like_python() {
        let v: Value = serde_json::from_str(include_str!("../testdata/palette_rank.json")).unwrap();
        for case in v["cases"].as_array().unwrap() {
            let recent: Vec<String> = serde_json::from_value(case[1].clone()).unwrap();
            let used: HashMap<String, i64> = serde_json::from_value(case[2].clone()).unwrap();
            let mut rows = rank(case[0].as_str().unwrap(), &recent, &used, &|n| matches!(n, Needs::TwoTraces | Needs::Cursors));
            // Python has no theme editor.
            rows.retain(|e| e.id != "theme-editor");
            let ids: Vec<&str> = rows.iter().map(|e| e.id.as_str()).collect();
            assert_eq!(ids, case[3].as_str().unwrap().split_whitespace().collect::<Vec<_>>(), "{case}");
            for e in &rows {
                assert_eq!(json!([e.label, e.shortcut]), v["lines"][&e.id]);
                assert_eq!(e.blocked.is_some(), ["compare", "limit-scope"].contains(&e.id.as_str()), "{}", e.id);
            }
        }
        for (id, sections) in v["presets"].as_object().unwrap() {
            let mut ours = preset(id).to_vec();
            ours.sort();
            assert_eq!(json!(ours), *sections, "{id}");
        }
    }
}
