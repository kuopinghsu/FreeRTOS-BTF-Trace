//! Right-panel pages (Statistics, Marks, Find, Legend, AI) and helpers.

use crate::app::{BtfApp, RightTab};
use crate::doc::Doc;
use crate::theme::*;
use egui::{Align, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::compare_dialog::qt_text;
use crate::notebook_dialog::{adv, btn_w, check_box_at, chevron, field_at, label_h, line_edit_text, semi, placeholder_color, qbtn_at, edit_row, qcombo_padded, reg, text_at, wrap_galley, Combo};

#[derive(Default)]
pub struct PanelState {
    pub find_focus: bool,
    /// What the Find page holds while no trace is open.
    find_text: String,
    find_mode: usize,
    /// The selected task that the legend has scrolled to.
    legend_shown: Option<String>,
    /// How high the legend's core buttons were.
    legend_chips_h: f32,
    pub marks: crate::marks_panel::MarksState,
}

/// `FIND_MODE_CHOICES`
pub const FIND_MODES: [(&str, &str); 8] = [
    ("Contains", "Substring match on task names (merge key / display name), tag channel names/aliases, and annotation notes."),
    ("Exact", "Whole-string match on task names or tag channel names/aliases."),
    ("Regex", "Case-insensitive regular expression on task names, tag channel names/aliases, and annotation notes."),
    ("Migrations", "Core-migration boundaries. Match a task name or a core (from / to), e.g. Core_0 or CS[22]."),
    ("STI", "Software-trace items: channel name/alias, event verb, note, and core (tags, TICK, mutex notes, …)."),
    ("Intervals", "Paired interval_start / interval_stop spans and interval STI notes (id, task, times)."),
    ("Lifecycle", "Task create / delete / suspend / resume STI notes on the task channel."),
    ("Pointers", "Mutex, semaphore, and queue object pointers (0x…) and sync-object notes."),
];

pub fn right_panel(ui: &mut Ui, app: &mut BtfApp) {
    match app.right_tab {
        RightTab::Marks => return crate::marks_panel::show(ui, app),
        RightTab::Stats => return stats_page(ui, app),
        RightTab::Find => return find_page(ui, app),
        RightTab::Legend => return legend_page(ui, app),
        RightTab::Ai => crate::ai_panel::show(ui, app),
    }
}

// ---------------------------------------------------------------- Statistics

/// The panel's export row. True when Export HTML was clicked.
fn stats_footer(ui: &mut Ui, app: &mut BtfApp, tk: &Tokens, loaded: bool) -> bool {
    use crate::notebook_dialog::{adv, check_box_at, label_h, qbtn_at, reg, text_at};
    const NAME: &str = "Anonymize";
    let px = app.ui_font_px();
    let l = label_h(ui, px);
    let r = ui.max_rect();
    let row = Rect::from_min_size(Pos2::new(r.left(), r.top()), egui::vec2(r.width(), l.max(18.0)));
    let hit = row.with_max_x(row.left() + 26.0 + adv(ui, NAME, &reg(px)).ceil());
    let resp = ui.interact(hit, ui.scope_id().with("anonymize"), if loaded { egui::Sense::click() } else { egui::Sense::hover() });
    check_box_at(ui, tk, Pos2::new(row.left(), row.center().y - 9.0), app.stats.export_anonymize);
    text_at(ui, row.with_min_x(row.left() + 26.0), NAME, reg(px), tk.fg);
    if resp.on_hover_text("Replace task names with stable Task-N aliases in the exported report").clicked() {
        app.stats.export_anonymize = !app.stats.export_anonymize;
    }
    let btn = Rect::from_min_size(Pos2::new(r.left(), row.bottom() + 8.0), egui::vec2(r.width(), control_h(px)));
    crate::demo_host::mark(ui.ctx(), "stats:export", btn);
    qbtn_at(ui, tk, px, btn, "Export HTML", loaded, ui.scope_id().with("stats_export"))
        .on_hover_text("Export statistics as an HTML report (each table has Search / Show all and a CSV download)")
        .clicked()
}

fn stats_page(ui: &mut Ui, app: &mut BtfApp) {
    use crate::stats_panel::{StatsAction, StatsInput};
    let tk = app.tokens();
    let mut limit = app.limit_to_cursors;
    let snap = app
        .doc()
        .map(|d| (d.trace.clone(), d.cursor_range(), d.cursors.len()));
    let inp = snap.as_ref().map(|(trace, rng, n)| StatsInput {
        trace,
        scope: if limit { *rng } else { None },
        n_cursors: *n,
        has_two_cursors: rng.is_some(),
        filter_label: app.doc().and_then(|d| d.filter_summary()),
        thresholds: app.thresholds.clone(),
    });
    let loaded = inp.is_some();
    // The footer keeps its place below the scrolling body.
    let full = ui.available_rect_before_wrap().shrink(1.0);
    let line = crate::notebook_dialog::label_h(ui, app.ui_font_px());
    let foot = full.with_min_y((full.bottom() - line.max(18.0) - control_h(app.ui_font_px()) - 30.0).max(full.top()));
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(full.with_max_y(foot.top())));
    let actions = crate::stats_panel::show(&mut body, &mut app.stats, inp, &mut limit, &tk);
    ui.painter().hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, tk.sep));
    let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(foot.shrink2(Vec2::new(12.0, 10.0))));
    let export = stats_footer(&mut fui, app, &tk, loaded);
    ui.allocate_rect(full, egui::Sense::hover());
    if export {
        app.export_statistics_html(None);
    }
    app.limit_to_cursors = limit;
    let mut section: Option<String> = None;
    let mut plain_section: Option<String> = None;
    let mut plot_req: Option<(String, String)> = None;
    let mut ai_req: Option<(String, String)> = None;
    let mut filter_req: Option<(Vec<String>, String)> = None;
    let mut pair_req: Option<(String, String, bool)> = None;
    let mut settings_req: Option<&str> = None;
    let mut reference: Option<String> = None;
    let mut tag_req: Option<(String, egui::Pos2)> = None;
    // Flatten Multi(...) into a plain sequence.
    let mut flat = vec![];
    let mut stack: Vec<StatsAction> = actions.into_iter().rev().collect();
    while let Some(a) = stack.pop() {
        match a {
            StatsAction::Multi(v) => stack.extend(v.into_iter().rev()),
            other => flat.push(other),
        }
    }
    for a in flat {
        let Some(d) = app.doc_mut() else { break };
        match a {
            StatsAction::JumpNs(ns) => {
                d.jump_to(ns as f64);
                app.record_evidence(ns, "", "Show on timeline");
            }
            StatsAction::SelectTask(mk) => {
                d.toggle_task(&mk);
            }
            StatsAction::ShowTask(mk) => d.select_task(&mk),
            StatsAction::JumpTask { mk, ns } => {
                d.select_task(&mk);
                d.jump_to(ns as f64);
            }
            StatsAction::Point { payload, ns, note } => {
                crate::app::plot_jump(d, &payload, ns);
                d.ensure_annotation(ns, &note);
            }
            StatsAction::ShowCore(c) => {
                d.core_view = true;
                d.expanded_cores.insert(c);
            }
            StatsAction::Range(lo, hi) => d.zoom_to_range(lo as f64, hi as f64),
            StatsAction::Explore {
                lo,
                hi,
                mk,
                section: sec,
                ns,
                note,
            } => {
                d.ensure_annotation(ns, &note);
                let hi = hi.max(lo + 1);
                d.set_range_cursors(lo, hi);
                let pad = ((hi - lo) as f64 * 0.05).max(1.0);
                let (tmin, tmax) = (d.trace.time_min as f64, d.trace.time_max as f64);
                d.zoom_to_range((lo as f64 - pad).max(tmin), (hi as f64 + pad).min(tmax));
                if !mk.is_empty() {
                    d.locked_task = Some(mk.clone());
                    d.locked_segment = None;
                    d.show_task_row(&mk, crate::doc::RevealHow::IfCut);
                }
                d.center_on(ns as f64);
                section = Some(sec);
            }
            StatsAction::Section(sec) => plain_section = Some(sec),
            StatsAction::Multi(_) => {}
            StatsAction::PickCore(c) => app.stats.core_cell = Some(c),
            StatsAction::PickPair(from, to) => app.stats.pair_sel = Some((from, to)),
            StatsAction::TagMenu { channel, at } => tag_req = Some((channel, at)),
            StatsAction::OpenSettings(page) => settings_req = Some(page),
            StatsAction::Reference(sec) => reference = Some(sec),
            StatsAction::Plot { kind, key } => plot_req = Some((kind, key)),
            StatsAction::AskAi { template, extra } => ai_req = Some((template, extra)),
            StatsAction::FilterTimeline { mks, label } => filter_req = Some((mks, label)),
            StatsAction::PairInspector { from, to, bounce } => pair_req = Some((from, to, bounce)),
        }
    }
    if let Some((tid, extra)) = ai_req {
        app.on_stats_query_ai(&tid, &extra);
    }
    if let Some((mks, label)) = filter_req {
        app.filter_timeline_tasks(mks, &label);
    }
    if let Some((from, to, bounce)) = pair_req {
        app.open_pair_inspector(&from, &to, bounce, false);
    }
    if let Some(sec) = reference {
        app.open_stats_reference(&sec);
    }
    if let Some(page) = settings_req {
        app.open_settings_at(page);
        // Where the deadlines are set.
        if let Some(st) = app.settings_ui.as_mut() {
            st.goto = Some("Analysis thresholds");
        }
    }
    if let Some((kind, key)) = plot_req {
        app.open_plot(&kind, &key);
    }
    if let Some(sec) = section {
        app.limit_to_cursors = true;
        app.stats.scroll_to_section(&sec);
    }
    if let Some((channel, at)) = tag_req {
        app.open_tag_menu(ui.ctx(), &channel, at);
    }
    if let Some(sec) = plain_section {
        app.stats.scroll_to_section(&sec);
    }
}

// ---------------------------------------------------------------- Find

/// The keys of [`FIND_MODES`], as `normalize_find_mode` takes them.
const FIND_KEYS: [&str; 8] = ["contains", "exact", "regex", "migrations", "sti", "intervals", "lifecycle", "pointers"];

/// `TraceTabVM.recompute_find_hits`
pub fn recompute_find(d: &mut Doc) {
    let notes: Vec<(i64, String)> = d.annotations.iter().map(|m| (m.ns, m.label.clone())).collect();
    let key = FIND_KEYS[d.find_mode.min(FIND_KEYS.len() - 1)];
    d.find_hits = btf_core::ai::exec_trace::recompute_find_hits(&d.trace, &d.find_query, key, &notes).map(|r| r.0).unwrap_or_default();
    d.find_pos = None;
    d.find_marker = None;
    d.find_notes = notes;
}

/// Find searches the notes of annotations too: after one was added, changed or
/// deleted, the hits are worked out again. The current one stays if it still is one.
pub fn sync_find(d: &mut Doc) {
    let same = || d.annotations.iter().map(|m| (m.ns, &m.label)).eq(d.find_notes.iter().map(|n| (n.0, &n.1)));
    if d.find_query.trim().is_empty() || same() {
        return;
    }
    let at = d.find_marker;
    recompute_find(d);
    d.find_pos = at.and_then(|ns| d.find_hits.binary_search(&ns).ok());
    d.find_marker = at.filter(|_| d.find_pos.is_some());
}

pub fn find_step(d: &mut Doc, forward: bool) {
    let n = d.find_hits.len();
    if n == 0 {
        return;
    }
    let next = match d.find_pos {
        Some(p) => {
            if forward {
                (p + 1) % n
            } else {
                (p + n - 1) % n
            }
        }
        None => {
            let c = d.t0 + d.time_px() as f64 * d.tpp / 2.0;
            if forward {
                d.find_hits.partition_point(|h| *h as f64 <= c) % n
            } else {
                (d.find_hits.partition_point(|h| (*h as f64) < c) + n - 1) % n
            }
        }
    };
    d.find_pos = Some(next);
    let ns = d.find_hits[next];
    d.find_marker = Some(ns);
    d.center_on(ns as f64);
}

/// `find_host`: the find bar, the Match row, and the empty state or a note.
fn find_page(ui: &mut Ui, app: &mut BtfApp) {
    let tk = app.tokens();
    let px = app.ui_font_px();
    let focus = std::mem::take(&mut app.panels.find_focus);
    let page = ui.available_rect_before_wrap();
    ui.allocate_rect(page, Sense::hover());
    let area = page.shrink(14.0);
    let id = ui.scope_id().with("find");
    // Without a trace the page only keeps what is typed.
    let (mut query, mut mode, hits, pos) = match app.doc_mut() {
        Some(d) => (std::mem::take(&mut d.find_query), d.find_mode, d.find_hits.len(), d.find_pos),
        None => (std::mem::take(&mut app.panels.find_text), app.panels.find_mode, 0, None),
    };
    let mut step: Option<bool> = None;
    let mut example = false;

    let small = (px * 0.92).round();
    let h = control_h(px) + 2.0;
    let bar = Rect::from_min_size(area.min, Vec2::new(area.width(), h));
    let qid = id.with("query");
    field_at(ui, &tk, bar, ui.memory(|m| m.has_focus(qid)));
    let next = Rect::from_center_size(Pos2::new(bar.right() - 16.0, bar.center().y), Vec2::splat(24.0));
    let prev = next.translate(Vec2::new(-24.0, 0.0));
    let count = if hits > 0 { format!("{} / {hits}", pos.map_or(1, |p| p + 1)) } else { String::new() };
    let count_w = adv(ui, &count, &reg(small)).ceil();
    qt_text(ui, ui.painter(), prev.left() - 4.0, bar, Align::Max, &count, reg(small), tk.fg_dim);
    let clear = Rect::from_center_size(Pos2::new(prev.left() - count_w - 20.0, bar.center().y), Vec2::splat(22.0));
    crate::form::lens(ui.painter(), Pos2::new(bar.left() + 17.0, bar.center().y), tk.fg_dim);
    let text = bar.with_min_x(bar.left() + 32.0).with_max_x(if query.is_empty() { prev.left() - 4.0 } else { clear.left() - 2.0 });
    let row = edit_row(ui, text, &reg(px));
    let hint = crate::compare_dialog::elide_f(ui, "Find task, annotation, migration…", reg(px), text.width());
    let r = line_edit_text(ui, row, &mut query, qid, &hint, px, tk.fg, placeholder_color(&tk), false)
        .on_hover_text("Search the active tab. Enter = next match; Shift+Enter / F3 / Shift+F3 step hits on the timeline.");
    if focus {
        r.request_focus();
    }
    let mut changed = r.changed();
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        step = Some(true);
        r.request_focus();
    }
    if !query.is_empty() && crate::win::close_at(ui, &tk, clear, id.with("clear")).on_hover_text("Clear").clicked() {
        query.clear();
        changed = true;
        r.request_focus();
    }
    for (name, r) in [("find/clear", clear), ("find/prev", prev), ("find/next", next)] {
        crate::win::mark(ui.ctx(), name, r);
    }
    for (r, turn, fwd, tip) in [(prev, 0.25, false, "Find previous match  (Shift+F3)"), (next, 0.75, true, "Find next match  (F3)")] {
        let resp = ui.interact(r, id.with(("step", fwd)), if hits > 0 { Sense::click() } else { Sense::hover() });
        if hits > 0 && resp.hovered() {
            ui.painter().rect_filled(r, R_SM, tk.hover);
        }
        let c = if hits == 0 { tk.tb_disabled } else { tk.fg };
        chevron(ui.painter(), r.center(), 9.0, turn, c);
        if resp.on_hover_text(tip).clicked() {
            step = Some(fwd);
        }
    }

    // The Match row.
    let l = label_h(ui, px);
    let lw = adv(ui, "Match", &reg(px)).ceil();
    let row = Rect::from_min_size(Pos2::new(area.left(), bar.bottom() + 10.0), Vec2::new(area.width(), control_h(px)));
    text_at(ui, row, "Match", reg(px), tk.fg_dim);
    let names = FIND_MODES.map(|m| m.0.to_string());
    let tips = FIND_MODES.map(|m| m.1);
    let look = Combo { tip: tips[mode.min(tips.len() - 1)], tips: &tips };
    if let Some(i) = qcombo_padded(ui, &tk, px, row.with_min_x(row.left() + lw + 12.0), &names, mode, id.with("mode"), look) {
        mode = i;
        changed = true;
    }

    let below = Rect::from_min_max(Pos2::new(area.left(), row.bottom() + 14.0), area.max);
    if query.trim().is_empty() {
        // `_find_empty`
        let icon = Rect::from_min_size(Pos2::new(below.center().x - 14.0, below.top() + 28.0), Vec2::splat(28.0));
        ui.put(icon, crate::icons::ic("findbig", crate::icons::IC_FIND, tk.tb_disabled, 28.0));
        let g = wrap_galley(ui, "Enter a task name, annotation, or migration to search.", reg(px), tk.fg_dim, below.width() - 8.0, 0.0);
        let mut y = icon.bottom() + 14.0;
        for line in &g.rows {
            let r = Rect::from_min_size(Pos2::new(below.left(), y), Vec2::new(below.width(), l));
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, line.text().trim(), reg(px), tk.fg_dim);
            y += l;
        }
        let mono = egui::FontId::monospace(small);
        let chips = ["IDLE", "TICK", "Core_0"].map(|s| (s, (adv(ui, s, &mono) + 2.0 * adv(ui, " ", &mono)).round() + 26.0));
        let mut x = (below.center().x - (chips.iter().map(|c| c.1).sum::<f32>() + 12.0) / 2.0).round();
        for (s, w) in chips {
            let r = Rect::from_min_size(Pos2::new(x, y + 14.0), Vec2::new(w, control_h(small) - 2.0));
            let resp = ui.interact(r, id.with(("example", s)), Sense::click());
            let (fill, edge, c) = if resp.hovered() { (tk.hover, tk.control_border, tk.fg) } else { (tk.menu_bg, tk.sep, tk.fg_dim) };
            ui.painter().rect(r, r.height() / 2.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, s, mono.clone(), c);
            if resp.clicked() {
                query = s.into();
                example = true;
            }
            x += w + 6.0;
        }
    } else if hits == 0 && app.has_trace() {
        let g = wrap_galley(ui, "No matches in the current Scope. Try a different Match mode.", reg(px), tk.fg_dim, below.width(), 0.0);
        ui.painter().galley(below.min, g, tk.fg_dim);
    }

    app.panels.find_focus = example;
    let Some(d) = app.doc_mut() else {
        (app.panels.find_text, app.panels.find_mode) = (query, mode);
        return;
    };
    (d.find_query, d.find_mode) = (query, mode);
    if changed || example {
        recompute_find(d);
    }
    if let Some(f) = step {
        find_step(d, f);
    }
}

// ---------------------------------------------------------------- Legend

/// `_LegendWidget`
fn legend_page(ui: &mut Ui, app: &mut BtfApp) {
    let tk = app.tokens();
    let (dark, cb) = (app.dark, app.cfg.colorblind);
    let px = app.ui_font_px();
    let page = ui.available_rect_before_wrap();
    let id = ui.scope_id().with("legend");
    // A click beside the tasks takes the highlight away.
    let back = ui.interact(page, id, Sense::click());
    ui.allocate_rect(page, Sense::hover());
    let area = page.shrink(14.0);
    let (left, w) = (area.left(), area.width());
    let l = label_h(ui, px);
    let at = |y: f32, h: f32| Rect::from_min_size(Pos2::new(left, y), Vec2::new(w, h));
    let unlock = back.clicked();
    let mut clear_filter = false;
    let (mut nothing, mut off) = (String::new(), false);

    let field = at(area.top(), control_h(px) + 2.0);
    let check = at(field.bottom() + 10.0, l.max(20.0));
    let shown_lock = std::mem::take(&mut app.panels.legend_shown);
    let chips_h = std::mem::take(&mut app.panels.legend_chips_h);
    let mut doc = app.doc_mut();
    let (text, migrated) = match &mut doc {
        Some(d) => (&mut d.legend_filter, &mut d.migrated_only),
        None => (&mut nothing, &mut off),
    };
    crate::form::search_at(ui, &tk, px, field, id.with("filter"), text, "Filter tasks…");
    let hit = check.with_max_x((left + 26.0 + adv(ui, "Migrated tasks only", &reg(px)).ceil()).min(area.right()));
    let resp = ui.interact(hit, id.with("migrated"), Sense::click()).on_hover_text("Show only tasks that executed on two or more CPU cores");
    check_box_at(ui, &tk, Pos2::new(left, check.center().y - 9.0), *migrated);
    text_at(ui, check.with_min_x(left + 26.0), "Migrated tasks only", reg(px), tk.fg);
    if resp.clicked() {
        *migrated = !*migrated;
        if let Some(d) = doc.as_deref_mut().filter(|d| d.migrated_only) {
            d.heatmap_filter = None;
        }
    }
    let mut y = check.bottom() + 10.0;
    let accent = tk.accent_ui;
    if let Some((mks, label)) = doc.as_ref().and_then(|d| d.heatmap_filter.as_ref()) {
        // `_heatmap_banner`
        let bw = btn_w(ui, px, "Clear");
        let s = format!("Migration: {} ({})", if label.is_empty() { "tasks" } else { label }, mks.len());
        let g = wrap_galley(ui, &s, reg(px), accent, w - bw - 6.0, 0.0);
        let r = at(y, control_h(px).max(g.size().y));
        ui.painter().galley(Pos2::new(left, r.center().y - g.size().y / 2.0), g, accent);
        let b = Rect::from_center_size(Pos2::new(r.right() - bw / 2.0, r.center().y), Vec2::new(bw, control_h(px)));
        clear_filter = qbtn_at(ui, &tk, px, b, "Clear", true, id.with("clear")).on_hover_text("Show all tasks (clear Migration Filter)").clicked();
        y = r.bottom() + 8.0;
    }

    // `_cores_section`, at the bottom.
    let small = (px * 0.92).round();
    let mut bottom = area.bottom();
    let mut chips_used = 0.0;
    if let Some(d) = doc.as_deref_mut().filter(|d| d.trace.core_names.len() > 1) {
        let g = wrap_galley(ui, "Shared filter — also scopes the timeline & Cursors panel.", reg(small), tk.fg_dim, w, 0.0);
        let chips_h = if chips_h > 0.0 { chips_h } else { 20.0 };
        let top = bottom - g.size().y - 6.0 - chips_h;
        ui.painter().galley(Pos2::new(left, bottom - g.size().y), g, tk.fg_dim);
        chips_used = crate::marks_panel::core_chips(ui, &tk, px, d, left, top, area.right(), "legend") - top;
        if (chips_used - chips_h).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        bottom = top - 12.0;
    }

    let head = at(y, l);
    text_at(ui, head, "Tasks", semi(px), tk.fg_dim);
    let list = Rect::from_min_max(Pos2::new(left, head.bottom() + 6.0), Pos2::new(area.right(), bottom.max(head.bottom() + 24.0)));
    ui.painter().rect(list, R_LG, tk.win_base, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
    // The list takes the clicks on its empty part.
    ui.interact(list, id.with("list"), Sense::click());
    let mut lock_shown = None;
    if let Some(d) = doc {
        let t = d.trace.clone();
        let shown: Vec<&String> = t.tasks.iter().filter(|mk| d.task_matches_filter(mk)).collect();
        let row_h = row_h(px) - 1.0;
        let list = list.shrink(5.0);
        if shown.is_empty() && !t.tasks.is_empty() {
            text_at(ui, Rect::from_min_size(list.min + Vec2::new(8.0, 0.0), Vec2::new(w, row_h + 1.0)), "No tasks match the current filter.", reg(px), tk.fg_dim);
        }
        // A task that was just selected is scrolled into the list.
        let reveal = d.locked_task.as_ref().filter(|mk| shown_lock.as_ref() != Some(mk)).and_then(|mk| shown.iter().position(|s| s == &mk));
        let mut clicked: Option<String> = None;
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt("legend_list"));
        lui.set_clip_rect(list.intersect(ui.clip_rect()));
        lui.spacing_mut().item_spacing = Vec2::ZERO;
        crate::notebook_dialog::qt_scroll(&mut lui, |ui, look| {
            let area = egui::ScrollArea::vertical().id_salt("legend_tasks").max_height(list.height()).min_scrolled_height(1.0).auto_shrink([false, false]);
            area.show_rows(ui, row_h, shown.len(), |ui, range| {
                ui.set_style(look);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let top = ui.max_rect().top();
                if let Some(i) = reveal {
                    let y = top + (i as f32 - range.start as f32) * row_h;
                    ui.scroll_to_rect(Rect::from_min_size(Pos2::new(list.left(), y), Vec2::new(1.0, row_h)), None);
                }
                for mk in &shown[range] {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                    let raw = t.task_repr.get(*mk).map_or(mk.as_str(), |s| s.as_str());
                    if resp.hovered() {
                        d.hover_task = Some((*mk).clone());
                        ui.painter().rect_filled(r, R_SM, tk.hover);
                    } else if d.locked_task.as_ref() == Some(mk) {
                        ui.painter().rect_filled(r, R_SM, tk.selected);
                    }
                    let swatch = Rect::from_center_size(Pos2::new(r.left() + 15.0, r.center().y), Vec2::splat(12.0));
                    ui.painter().rect_filled(swatch, 3.0, task_color(raw, dark, cb));
                    let c = if d.heatmap_filter.is_some() { accent } else { tk.fg };
                    text_at(ui, r.with_min_x(r.left() + 31.0), &t.task_label(mk), reg(px), c);
                    let tip = format!("{raw}\nClick to Select, hover to Highlight");
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        clicked = Some((*mk).clone());
                    }
                }
            })
        });
        if let Some(mk) = clicked {
            d.toggle_task(&mk);
        }
        if unlock {
            d.locked_task = None;
            d.locked_segment = None;
        }
        lock_shown = d.locked_task.clone();
    }
    app.panels.legend_shown = lock_shown;
    app.panels.legend_chips_h = chips_used;
    if clear_filter {
        app.clear_timeline_filter();
    }
}

// ---------------------------------------------------------------- misc helpers

/// Shift+←/→: jump to the previous/next segment start beyond the viewport edge.
pub fn jump_boundary(d: &mut Doc, forward: bool) {
    let (lo, hi) = d.visible_range();
    let mut best: Option<i64> = None;
    for segs in d.trace.core_segs.values() {
        if forward {
            let i = segs.partition_point(|s| (s.start as f64) <= hi);
            if let Some(s) = segs.get(i) {
                best = Some(best.map_or(s.start, |b| b.min(s.start)));
            }
        } else {
            let i = segs.partition_point(|s| (s.start as f64) < lo);
            if i > 0 {
                let s = &segs[i - 1];
                best = Some(best.map_or(s.start, |b| b.max(s.start)));
            }
        }
    }
    if let Some(b) = best {
        d.center_on(b as f64);
    }
}

/// `_split_time_input`: the number of a time and how many nanoseconds its unit
/// has, `None` for a number without a unit.
pub(crate) fn split_time(s: &str) -> Option<(f64, Option<f64>)> {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)\s*(ns?|us?|ms?|s)?$").unwrap());
    // Two characters look like µ: the micro sign and the Greek letter mu.
    let s = s.trim().replace(['\u{b5}', '\u{3bc}'], "u");
    let c = RE.captures(&s)?;
    let v: f64 = c[1].parse().ok()?;
    let mult = match c.get(2).map(|m| m.as_str().to_lowercase()) {
        None => None,
        Some(u) => Some(match u.chars().next()? {
            'n' => 1.0,
            'u' => 1e3,
            'm' => 1e6,
            's' => 1e9,
            _ => return None,
        }),
    };
    (v * mult.unwrap_or(1.0)).is_finite().then_some((v, mult))
}

/// Parse "1.5 ms", "1500 us", "2 s" or a bare native-unit number.
pub fn parse_time_input(s: &str, ts: &str) -> Option<f64> {
    let (v, mult) = split_time(&s.replace(',', ""))?;
    let t = mult.map_or(v, |m| btf_core::timefmt::from_ns(v * m, ts));
    t.is_finite().then(|| t.round_ties_even())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `JumpTimeInputTests` in Python.
    #[test]
    fn times_typed_in_the_unit_of_the_trace() {
        for (text, scale, want) in [
            ("1.5 s", "us", Some(1_500_000.0)),
            ("1.5 s", "ns", Some(1_500_000_000.0)),
            ("2 ms", "ms", Some(2.0)),
            ("1.5 ns", "ps", Some(1500.0)),
            ("1500000", "us", Some(1_500_000.0)),
            ("1,500,000", "us", Some(1_500_000.0)),
            (".5 ms", "us", Some(500.0)),
            ("1e3", "us", Some(1000.0)),
            ("-4 us", "us", Some(-4.0)),
            ("abc", "us", None),
            ("", "us", None),
            ("1e999", "us", None),
            ("1e305 s", "ns", None),
        ] {
            assert_eq!(parse_time_input(text, scale), want, "{text} {scale}");
        }
    }

    #[test]
    fn both_characters_for_micro() {
        for text in ["1.5 \u{b5}s", "1.5 \u{3bc}s", "1.5\u{3bc}", "1.5 us", "1.5 US"] {
            assert_eq!(split_time(text), Some((1.5, Some(1e3))), "{text}");
            assert_eq!(parse_time_input(text, "ns"), Some(1500.0), "{text}");
        }
    }
}
