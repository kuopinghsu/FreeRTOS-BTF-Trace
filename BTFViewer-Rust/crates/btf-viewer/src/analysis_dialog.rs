//! The Analysis Findings window (`stats._AnalysisFindingsDialog`): a triage
//! queue of the findings on the left, the selected one on the right. What it
//! asks the app to do is in [`AnEvent`]; `analysis_host.rs` does it.
use crate::compare_dialog::{qt_line_h, qt_text};
use crate::notebook_dialog::{adv, bld, btn_w, check_box_at, chevron, combo_w, menu_btn_at, qbtn_at, qinput_dialog, qprimary_at, qt_scroll_bars, qt_scroll_style, reg, semi, text_at, TITLE_H};
use crate::theme::{control_h, readable_on, row_h, text_on, Tokens, R_LG, R_MD, R_SM};
use btf_core::analysis::{self as an, Filter, Queue, Row, Sort, Triage};
use btf_core::stats::ux::UxEvent;
use egui::{Align, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::Value;
use std::collections::HashSet;

/// What the findings were computed from; replaced by "Recalculate".
#[derive(Default)]
pub struct Data {
    pub findings: Vec<Value>,
    /// ` (C1–Cn)`, or empty for the whole trace.
    pub scope_title: String,
    /// The findings as text, without the triage record.
    pub text: String,
    pub context: an::Context,
}

pub enum AnEvent {
    /// "Apply cursors"
    Scope(Value),
    /// "Show on timeline"
    Evidence(Value),
    Statistics(&'static str),
    AddToInvestigation(Value),
    Ask { template: &'static str, finding: String, level: &'static str },
    SaveRecipe(String),
    SaveStory,
    SaveText,
    ExportPack,
    Recalculate,
    /// The divider was moved: the widths left and right of it.
    Split(f32, f32),
}

enum Prompt {
    None,
    Dismiss(String, String),
    Recipe(String),
}

pub struct AnalysisDialog {
    pub open: bool,
    pub data: Data,
    pub quality: Vec<String>,
    /// Statistics' events when the window opened, for the recommended scope.
    events: Vec<UxEvent>,
    time: (i64, i64),
    incidents: Vec<an::Incident>,
    /// The scope or filters changed since the findings were computed.
    stale: bool,
    queue: Queue,
    filter: Filter,
    sort: Sort,
    group: bool,
    collapsed: HashSet<String>,
    rows: Vec<Row>,
    counts: [usize; 3],
    /// Row of `rows` that is current.
    cur: usize,
    /// The selected finding and its "Recommended scope" line.
    sel: Option<(Value, String)>,
    scroll_to_cur: bool,
    /// Divider: the saved widths, then the left one and the width it is of.
    pub split: Option<(f32, f32)>,
    left: Option<(f32, f32)>,
    prompt: Prompt,
    pub reposition: bool,
    title_fix: f32,
    title_checked: bool,
    win_rect: Option<Rect>,
    test_menu: String,
}

const QUEUES: [(Queue, &str); 3] = [(Queue::Open, "Open"), (Queue::Done, "Done"), (Queue::Dismissed, "Dismissed")];
/// Around the content.
const PAD: f32 = 16.0;
/// Between the list and the details.
const SPLIT: f32 = 14.0;

fn s<'a>(f: &'a Value, k: &str) -> &'a str {
    f[k].as_str().unwrap_or("").trim()
}

fn title_of(f: &Value) -> &str {
    [s(f, "observation"), s(f, "title")].into_iter().find(|t| !t.is_empty()).unwrap_or("Finding")
}

/// The window's own colours.
struct Pal {
    muted: Color32,
    ink: Color32,
    border: Color32,
    ok: Color32,
}

fn pal(tk: &Tokens) -> Pal {
    Pal { muted: tk.fg_dim, ink: tk.fg, border: tk.sep, ok: readable_on(tk.win_base, tk.sem_ok, 4.5) }
}

struct Look<'a> {
    tk: &'a Tokens,
    p: Pal,
    /// Text size of the window.
    base: f32,
    hold: String,
}

#[cfg(test)]
fn mark(ui: &Ui, name: &str, r: Rect) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(("an_mark", name)), r));
}
#[cfg(not(test))]
fn mark(_: &Ui, _: &str, _: Rect) {}

/// Where the last frame drew a part of the window.
#[cfg(test)]
pub fn marked(ctx: &egui::Context, name: &str) -> Rect {
    ctx.data(|d| d.get_temp(egui::Id::unique(("an_mark", name)))).unwrap_or(Rect::NOTHING)
}

impl AnalysisDialog {
    pub fn new(data: Data, quality: Vec<String>, events: Vec<UxEvent>, time: (i64, i64), t: &Triage) -> Self {
        let mut d = AnalysisDialog {
            open: true,
            data: Data::default(),
            quality,
            events,
            time,
            incidents: vec![],
            stale: false,
            queue: Queue::Open,
            filter: Filter::default(),
            sort: Sort::Severity,
            group: true,
            collapsed: HashSet::new(),
            rows: vec![],
            counts: [0; 3],
            cur: 0,
            sel: None,
            scroll_to_cur: false,
            split: None,
            left: None,
            prompt: Prompt::None,
            reposition: true,
            title_fix: 0.0,
            title_checked: false,
            win_rect: None,
            test_menu: String::new(),
        };
        d.set_data(data, t);
        d
    }

    /// New findings (`_recalculate_context`).
    pub fn set_data(&mut self, data: Data, t: &Triage) {
        self.incidents = an::cluster_findings(&data.findings);
        self.data = data;
        self.stale = false;
        self.rebuild(t);
    }

    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// Id of the selected finding; empty when a group or nothing is.
    pub fn selected_id(&self) -> String {
        self.sel.as_ref().map(|f| s(&f.0, "id").to_string()).unwrap_or_default()
    }

    /// Ids of the findings in the list.
    #[cfg(test)]
    pub fn shown(&self) -> Vec<String> {
        self.rows.iter().map(|r| Self::row_id(r).to_string()).filter(|i| !i.is_empty()).collect()
    }

    /// Ids of the incidents in the list.
    #[cfg(test)]
    pub fn groups(&self) -> Vec<String> {
        self.rows.iter().filter_map(|r| if let Row::Header { id, .. } = r { Some(id.clone()) } else { None }).collect()
    }

    fn row_id(r: &Row) -> &str {
        match r {
            Row::Header { .. } => "",
            Row::Finding { card, .. } => s(card, "id"),
        }
    }

    /// `_rebuild_list`: the finding that was selected stays so, else the
    /// first one is.
    fn rebuild(&mut self, t: &Triage) {
        let cards = an::filtered_cards(&self.data.findings, self.sort, &self.filter);
        self.counts = QUEUES.map(|(q, _)| an::queue_count(&cards, t, q));
        let shown = cards.into_iter().filter(|f| t.queue(s(f, "id")) == self.queue).collect();
        self.rows = an::rows(shown, &self.incidents, self.group);
        let shut = &self.collapsed;
        self.rows.retain(|r| !matches!(r, Row::Finding { incident, .. } if shut.contains(incident)));
        let prev = self.selected_id();
        let same = self.rows.iter().position(|r| !prev.is_empty() && Self::row_id(r) == prev);
        let first = self.rows.iter().position(|r| matches!(r, Row::Finding { .. }));
        self.select(same.or(first).unwrap_or(0));
    }

    fn select(&mut self, row: usize) {
        self.cur = row;
        self.scroll_to_cur = true;
        self.sel = match self.rows.get(row) {
            Some(Row::Finding { card, .. }) => {
                let scope = an::best_finding_scope(card, &self.events, self.time.0, self.time.1).filter(|s| !s.reason.is_empty());
                let hint = match scope {
                    Some(s) => s.reason,
                    None => format!("cover {} (activation + waits).", [s(card, "title"), "Finding"].into_iter().find(|t| !t.is_empty()).unwrap()),
                };
                Some((card.clone(), format!("Recommended scope: {hint}")))
            }
            _ => None,
        };
    }

    /// A click on a row: a finding is selected, a group opens or closes.
    fn click(&mut self, row: usize, t: &Triage) {
        self.select(row);
        if let Some(Row::Header { id, .. }) = self.rows.get(row) {
            let id = id.clone();
            if !self.collapsed.remove(&id) {
                self.collapsed.insert(id);
            }
            self.rebuild(t);
        }
    }

    fn toggle_done(&mut self, t: &mut Triage) {
        let id = self.selected_id();
        if t.is_done(&id) {
            t.undo_done(&id);
        } else {
            t.done(&id);
        }
        self.rebuild(t);
    }

    fn toggle_dismiss(&mut self, t: &mut Triage) {
        let id = self.selected_id();
        if t.dismissed.contains_key(&id) {
            t.restore(&id);
            self.rebuild(t);
        } else {
            self.prompt = Prompt::Dismiss(id, "Not relevant".into());
        }
    }

    /// Test hook (`BTF_VIEWER_TEST_ANALYSIS`): `queue=dismissed`, `severity=warning`,
    /// `sort=2`, `group=0`, `row=4`, `click=0`, `done`, `dismiss`, `stale`,
    /// `menu=Ask AI ▾` (held open), comma-separated.
    pub fn test_script(&mut self, script: &str, t: &mut Triage) {
        for step in script.split(',') {
            let (k, v) = step.split_once('=').unwrap_or((step, ""));
            let n = v.parse().unwrap_or(0);
            match k {
                "queue" => self.queue = QUEUES.iter().find(|q| q.1.to_lowercase() == v).map_or(Queue::Open, |q| q.0),
                "severity" => self.filter.severity = v.into(),
                "sort" => self.sort = Sort::ALL[n],
                "group" => self.group = n > 0,
                "row" => self.select(n),
                "click" => self.click(n, t),
                "done" => self.toggle_done(t),
                "dismiss" => {
                    t.dismiss(&self.selected_id(), "Not relevant");
                    self.rebuild(t);
                }
                "stale" => self.stale = true,
                "menu" => self.test_menu = v.into(),
                _ => {}
            }
            if matches!(k, "queue" | "severity" | "sort" | "group") {
                self.rebuild(t);
            }
        }
    }

    // ------------------------------------------------------------ window

    pub fn show(&mut self, ctx: &egui::Context, tk: &Tokens, base: f32, ai_enabled: bool, t: &mut Triage) -> Vec<AnEvent> {
        let mut ev = vec![];
        let lk = Look { tk, p: pal(tk), base, hold: self.test_menu.clone() };
        let mut open = true;
        let client = Vec2::new(1080.0, 700.0);
        // The title bar's height is only known once it was drawn: `title_fix`.
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 2.0);
        let id = egui::Id::unique("analysis_findings_dialog");
        crate::win::activate(ctx, egui::Order::Middle, id, false);
        let esc = matches!(self.prompt, Prompt::None) && crate::win::esc(ctx, id);
        let title = format!("Analysis Findings{}", self.data.scope_title);
        let mut win = crate::win::framed(ctx, id, &title, tk.win_bg)
            .default_size(crate::win::fit(ctx, size))
            .min_size(crate::win::fit(ctx, Vec2::new(900.0, 480.0)));
        if self.reposition {
            let sz = crate::win::fit(ctx, size);
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Analysis Findings", None, sz);
            self.title_checked |= o.resized || sz.y < size.y;
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let c = crate::win::title(ui, &title, &mut open);
            client_h = Some(c.height());
            if std::env::var_os("BTF_VIEWER_TEST_ANALYSIS").is_some() {
                eprintln!("ANALYSIS_RECT {} {} {} {}", c.left(), c.top(), c.width(), c.height());
            }
            ui.style_mut().override_text_style = None;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.content(ui, &lk, c, ai_enabled, t, &mut ev);
            let rest = Rect::from_min_max(Pos2::new(c.left(), ui.cursor().top()), c.max);
            if rest.height() > 0.0 {
                ui.allocate_rect(rest, Sense::hover());
            }
        });
        if let (false, Some(h)) = (self.title_checked, client_h) {
            self.title_checked = true;
            let err = client.y - h;
            if err.abs() > 0.01 && err.abs() < 20.0 {
                self.title_fix += err;
                self.reposition = true;
                ctx.request_repaint();
            }
        }
        if let Some(r) = shown {
            self.win_rect = Some(r.response.rect);
        }
        self.keys(ctx, id);
        open &= !esc;
        self.prompts(ctx, &lk, t, &mut ev);
        self.open &= open;
        ev
    }

    fn keys(&mut self, ctx: &egui::Context, id: egui::Id) {
        use egui::Key;
        let busy = !matches!(self.prompt, Prompt::None) || egui::Popup::is_any_open(ctx) || ctx.egui_wants_keyboard_input();
        if busy || !crate::win::is_active(ctx, id) {
            return;
        }
        let hit = |k| ctx.input(|i| i.key_pressed(k));
        let last = self.rows.len().saturating_sub(1);
        let to = if hit(Key::ArrowDown) {
            (self.cur + 1).min(last)
        } else if hit(Key::ArrowUp) {
            self.cur.saturating_sub(1)
        } else if hit(Key::Home) {
            0
        } else if hit(Key::End) {
            last
        } else {
            return;
        };
        if to != self.cur && !self.rows.is_empty() {
            self.select(to);
            ctx.request_repaint();
        }
    }

    fn prompts(&mut self, ctx: &egui::Context, lk: &Look, t: &mut Triage, ev: &mut Vec<AnEvent>) {
        let (fix, parent) = (self.title_fix, self.win_rect);
        let ask = |title: &str, label: &str, text: &mut String| qinput_dialog(ctx, lk.tk, lk.base, fix, parent, title, label, text);
        match std::mem::replace(&mut self.prompt, Prompt::None) {
            Prompt::None => {}
            Prompt::Dismiss(id, mut why) => match ask("Dismiss finding", "Dismiss reason (short):", &mut why) {
                Some(true) => {
                    t.dismiss(&id, why.trim());
                    self.rebuild(t);
                }
                Some(false) => {}
                None => self.prompt = Prompt::Dismiss(id, why),
            },
            Prompt::Recipe(mut name) => match ask("Save recipe", "Template name:", &mut name) {
                Some(true) => ev.push(AnEvent::SaveRecipe(name)),
                Some(false) => {}
                None => self.prompt = Prompt::Recipe(name),
            },
        }
    }

    // ------------------------------------------------------------ content

    fn content(&mut self, ui: &mut Ui, lk: &Look, c: Rect, ai_enabled: bool, t: &mut Triage, ev: &mut Vec<AnEvent>) {
        let (x0, x1) = (c.left() + PAD, c.right() - PAD);
        let lh = qt_line_h(ui, lk.base);
        let btn = control_h(lk.base);

        // The queues, then what the findings are of.
        let mut y = c.top() + 14.0;
        let names: Vec<String> = QUEUES.iter().enumerate().map(|(i, q)| format!("{}  {}", q.1, self.counts[i])).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let bar = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(crate::form::segmented_w(ui, lk.base, &names), btn));
        let now = QUEUES.iter().position(|q| q.0 == self.queue).unwrap_or(0);
        let each = bar.width() / 3.0;
        for (i, (_, name)) in QUEUES.into_iter().enumerate() {
            mark(ui, &format!("queue:{name}"), Rect::from_min_size(bar.min + Vec2::new(i as f32 * each, 0.0), Vec2::new(each, btn)));
        }
        let id = ui.scope_id().with("an_queue");
        if let Some(i) = crate::form::segmented_at(ui, lk.tk, lk.base, bar, &names, now, id) {
            self.queue = QUEUES[i].0;
            self.rebuild(t);
        }
        let mut x = bar.right() + 14.0;
        let small = (lk.base * 0.9).round();
        let mut left: Vec<String> = self.data.context.lines();
        let more = adv(ui, "…", &reg(small)).ceil() + 18.0;
        while !left.is_empty() {
            let mut text = left.remove(0);
            let mut w = adv(ui, &text, &reg(small)).ceil() + 18.0;
            // "…" stands for those there is no room for.
            let mut hidden = String::new();
            if x + w + if left.is_empty() { 0.0 } else { more + 6.0 } > x1 {
                left.insert(0, text);
                hidden = left.join("\n");
                left.clear();
                (text, w) = ("…".into(), more);
            }
            let r = Rect::from_center_size(Pos2::new(x + w / 2.0, bar.center().y), Vec2::new(w, lh + 6.0));
            if !hidden.is_empty() {
                crate::win::mark(ui.ctx(), "context/more", r);
                ui.interact(r, ui.scope_id().with("an_context_more"), Sense::hover()).on_hover_text(hidden);
            }
            ui.painter().rect_filled(r, r.height() / 2.0, lk.tk.view_alt);
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, &text, reg(small), lk.p.muted);
            x = r.right() + 6.0;
        }
        y += btn + 12.0;
        if self.stale {
            y += self.stale_note(ui, lk, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, btn + 14.0)), ev) + 10.0;
        }

        y += self.filters(ui, lk, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, btn)), t) + 12.0;

        // Footer.
        let foot = c.bottom() - 14.0 - btn;
        self.footer(ui, lk, Rect::from_min_max(Pos2::new(x0, foot), Pos2::new(x1, foot + btn)), ai_enabled, ev);
        ui.painter().hline(c.x_range(), foot - 13.5, Stroke::new(1.0, lk.p.border));

        // List | details.
        let work = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, (foot - 26.0).max(y + 60.0)));
        let left = self.divider(ui, lk, work, ev);
        let list = Rect::from_min_max(work.min, Pos2::new(work.left() + left, work.bottom()));
        let detail = Rect::from_min_max(Pos2::new(list.right() + SPLIT, work.top()), work.max);
        self.list(ui, lk, list, t);
        self.detail(ui, lk, detail, t, ev);
    }

    /// "The scope changed", with the button that computes the findings again; its height.
    fn stale_note(&mut self, ui: &mut Ui, lk: &Look, r: Rect, ev: &mut Vec<AnEvent>) -> f32 {
        let tk = lk.tk;
        let fill = tk.wash(tk.sem_warn);
        ui.painter().rect(r, R_MD, fill, Stroke::new(1.0, tk.wash_border(tk.sem_warn)), StrokeKind::Inside);
        let text = "Recalculate with current context";
        let b = Rect::from_min_max(Pos2::new(r.right() - 7.0 - btn_w(ui, lk.base, text), r.top() + 7.0), r.max - Vec2::splat(7.0));
        let said = crate::compare_dialog::elide_f(ui, "The scope or the filters changed since these findings were computed.", reg(lk.base), b.left() - r.left() - 26.0);
        text_at(ui, r.with_min_x(r.left() + 14.0), &said, reg(lk.base), readable_on(fill, tk.fg, 4.5));
        mark(ui, "recalc", b);
        let id = ui.scope_id().with("an_recalc");
        if qbtn_at(ui, tk, lk.base, b, text, true, id).clicked() {
            ev.push(AnEvent::Recalculate);
        }
        r.height()
    }

    /// The filters in rows as wide as `at`; the height they take.
    fn filters(&mut self, ui: &mut Ui, lk: &Look, at: Rect, t: &Triage) -> f32 {
        let cats = an::categories(&self.data.findings);
        let title = |c: &&str| {
            let mut ch = c.chars();
            ch.next().map(|f| f.to_uppercase().chain(ch).collect::<String>()).unwrap_or_default()
        };
        let all = |items: Vec<(&'static str, String)>| {
            let mut v = vec![("", "All".to_string())];
            v.extend(items);
            v
        };
        let named = |items: &[(&'static str, &str)]| all(items.iter().map(|(k, l)| (*k, l.to_string())).collect());
        let menus = [
            ("Severity", named(&[("error", "Critical"), ("warning", "Warning"), ("info", "Info")])),
            ("Evidence", named(&[("direct", "Direct"), ("derived", "Derived"), ("estimated", "Estimated")])),
            ("Category", all(cats.iter().map(|c| (*c, title(c))).collect())),
            ("Sort", Sort::ALL.iter().map(|s| ("", s.label().to_string())).collect()),
        ];
        let (mut x, mut y, h) = (at.left(), at.top(), at.height());
        let mut changed = false;
        let mut place = |w: f32| {
            if x + w > at.right() && x > at.left() {
                (x, y) = (at.left(), y + h + 8.0);
            }
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            x = r.right() + 16.0;
            r
        };
        for (i, (label, items)) in menus.into_iter().enumerate() {
            let names: Vec<String> = items.iter().map(|i| i.1.clone()).collect();
            let lw = adv(ui, label, &reg(lk.base)).ceil() + 8.0;
            let all = place(lw + combo_w(ui, lk.base, &names));
            text_at(ui, all, label, reg(lk.base), lk.p.muted);
            let r = all.with_min_x(all.left() + lw);
            let now = match i {
                0 => &self.filter.severity,
                1 => &self.filter.evidence,
                2 => &self.filter.category,
                _ => "",
            };
            let sel = if i == 3 { Sort::ALL.iter().position(|s| *s == self.sort) } else { items.iter().position(|(k, _)| *k == now) };
            if let Some(n) = combo(ui, lk, r, &names, sel, label) {
                let key = items[n].0.to_string();
                match i {
                    0 => self.filter.severity = key,
                    1 => self.filter.evidence = key,
                    2 => self.filter.category = key,
                    _ => self.sort = Sort::ALL[n],
                }
                changed = true;
            }
            mark(ui, label, r);
        }
        let text = "Group incidents";
        let r = place(adv(ui, text, &reg(lk.base)).ceil() + 28.0);
        let resp = ui.interact(r, ui.scope_id().with("an_group"), Sense::click());
        check_box_at(ui, lk.tk, Pos2::new(r.left(), (r.center().y - 9.0).round()), self.group);
        text_at(ui, r.with_min_x(r.left() + 26.0), text, reg(lk.base), lk.p.ink);
        mark(ui, "group", r);
        if resp.clicked() {
            self.group = !self.group;
            changed = true;
        }
        if changed {
            self.rebuild(t);
        }
        r.bottom() - at.top()
    }

    /// The divider between the list and the details; returns the list's width.
    fn divider(&mut self, ui: &mut Ui, lk: &Look, work: Rect, ev: &mut Vec<AnEvent>) -> f32 {
        let total = work.width() - SPLIT;
        let fit = |l: f32| l.min(total - 200.0).max(160.0);
        let mut left = match self.left {
            // A larger window gives the list two fifths of what it gains.
            Some((l, of)) => fit(l + (total - of) * 0.4),
            None => {
                let (a, b) = self.split.filter(|s| s.0 + s.1 > 0.0).unwrap_or((400.0, 600.0));
                fit((total * a / (a + b)).floor())
            }
        };
        let r = Rect::from_min_size(Pos2::new(work.left() + left, work.top()), Vec2::new(SPLIT, work.height()));
        let resp = ui.interact(r, ui.scope_id().with("an_split"), Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        if resp.hovered() || resp.dragged() {
            let bar = Rect::from_center_size(r.center(), Vec2::new(3.0, 40.0));
            ui.painter().rect_filled(bar, 1.5, lk.tk.accent_ui);
        }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                left = fit((p.x - work.left() - SPLIT / 2.0).round());
            }
        }
        if resp.drag_stopped() {
            ev.push(AnEvent::Split(left, total - left));
        }
        mark(ui, "split", r);
        self.left = Some((left, total));
        left
    }

    // ------------------------------------------------------------ list

    fn list(&mut self, ui: &mut Ui, lk: &Look, r: Rect, t: &Triage) {
        let p = &lk.p;
        ui.painter().rect(r, R_LG, lk.tk.win_base, Stroke::new(1.0, lk.tk.sep), StrokeKind::Inside);
        let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(5.0)).layout(Layout::top_down(Align::Min)));
        qt_scroll_style(&mut lu, lk.tk);
        let fm_h = qt_line_h(&lu, lk.base);
        let to_cur = std::mem::take(&mut self.scroll_to_cur);
        let mut clicked = None;
        let out = egui::ScrollArea::vertical().id_salt("an_list").auto_shrink(false).show(&mut lu, |ui| {
            let w = ui.available_width() - 4.0;
            if self.rows.is_empty() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, fm_h + 11.0), Sense::hover());
                text_at(ui, r.translate(Vec2::new(13.0, 0.0)), "No findings in this queue", reg(lk.base), p.ink);
                return;
            }
            for (i, row) in self.rows.iter().enumerate() {
                let h = match row {
                    Row::Header { .. } => fm_h + 14.0,
                    Row::Finding { card, .. } => fm_h * if meta(card, t).is_empty() { 1.0 } else { 2.0 } + 16.0,
                };
                // Every item has 2 px of space around it.
                let (cell, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, h + 4.0), Sense::hover());
                let item = cell.shrink(2.0);
                if i == self.cur && to_cur {
                    ui.scroll_to_rect(cell, None);
                }
                if !ui.is_rect_visible(cell) {
                    continue;
                }
                let resp = ui.interact(item, ui.scope_id().with(("an_row", i)), Sense::click());
                if i == self.cur {
                    ui.painter().rect_filled(item, R_MD, lk.tk.selected);
                } else if resp.hovered() {
                    ui.painter().rect_filled(item, R_MD, lk.tk.hover);
                }
                let r = item.shrink2(Vec2::new(6.0, 2.0));
                match row {
                    Row::Header { id, label, count } => {
                        let open = !self.collapsed.contains(id);
                        chevron(ui.painter(), Pos2::new(r.left() + 6.0, r.center().y), 9.0, if open { 0.0 } else { 0.75 }, p.muted);
                        let ink = if i == self.cur { lk.tk.on_selected } else { p.ink };
                        let more = format!("{count} related");
                        let room = r.width() - 24.0 - adv(ui, &more, &reg(lk.base)) - 14.0;
                        let label = crate::compare_dialog::elide_f(ui, label, bld(lk.base), room.max(1.0));
                        text_at(ui, r.with_min_x(r.left() + 20.0), &label, bld(lk.base), ink);
                        qt_text(ui, ui.painter(), r.right() - 4.0, r, Align::Max, &more, reg(lk.base), if i == self.cur { ink } else { p.muted });
                        mark(ui, id, item);
                    }
                    Row::Finding { card, incident } => {
                        self.finding_row(ui, lk, r, card, !incident.is_empty(), i == self.cur, t);
                        mark(ui, s(card, "id"), item);
                    }
                }
                // Qt selects on the press.
                if resp.is_pointer_button_down_on() && i != self.cur || resp.clicked() {
                    clicked = Some((i, resp.clicked()));
                }
            }
        });
        qt_scroll_bars(&lu, &out, lk.tk);
        match clicked {
            Some((i, true)) => self.click(i, t),
            Some((i, false)) => {
                self.select(i);
                self.scroll_to_cur = false;
            }
            None => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finding_row(&self, ui: &Ui, lk: &Look, r: Rect, card: &Value, in_group: bool, chosen: bool, t: &Triage) {
        let p = &lk.p;
        let ok = s(card, "id") == "load_balance_ok";
        let (badge, c) = severity(card, lk);
        let x = r.left() + if in_group { 14.0 } else { 0.0 };
        let text = Rect::from_min_max(Pos2::new(x + 30.0, r.top() + 4.0), Pos2::new(r.right() - 4.0, r.bottom() - 4.0));
        let meta = meta(card, t);
        let line_h = if meta.is_empty() { text.height() } else { text.height() / 2.0 };
        let line = |i: f32| Rect::from_min_size(text.min + Vec2::new(0.0, i * line_h), Vec2::new(text.width(), line_h));
        pill(ui, Pos2::new(x + 13.0, line(0.0).center().y), badge, c);
        let (ink, dim) = if chosen { (lk.tk.on_selected, crate::theme::mix(lk.tk.selected, lk.tk.on_selected, 0.75)) } else { (if ok { p.ok } else { p.ink }, p.muted) };
        let fit = |s: &str, f: FontId| crate::compare_dialog::elide_f(ui, s, f, text.width().max(1.0));
        let head = fit(&format!("{}{}", self.prefix(card, " "), title_of(card)), semi(lk.base));
        qt_text(ui, ui.painter(), text.left(), line(0.0), Align::Min, &head, semi(lk.base), ink);
        if !meta.is_empty() {
            qt_text(ui, ui.painter(), text.left(), line(1.0), Align::Min, &fit(&meta, reg(lk.base)), reg(lk.base), dim);
        }
    }

    /// `[I2]` and *gap* for a finding of an incident.
    fn prefix(&self, card: &Value, gap: &str) -> String {
        match an::incident_of(&self.incidents, s(card, "id"), title_of(card)) {
            "" => String::new(),
            id => format!("[{id}]{gap}"),
        }
    }

    // ------------------------------------------------------------ details

    fn detail(&mut self, ui: &mut Ui, lk: &Look, r: Rect, t: &mut Triage, ev: &mut Vec<AnEvent>) {
        let p = &lk.p;
        let mut du = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
        du.set_clip_rect(r.intersect(ui.clip_rect()));
        let Some((card, hint)) = self.sel.clone() else {
            let line = Rect::from_min_size(r.min, Vec2::new(r.width(), qt_line_h(ui, lk.base)));
            qt_text(&du, du.painter(), r.center().x, line, Align::Center, "Select a finding to see details.", reg(lk.base), p.muted);
            return;
        };
        qt_scroll_style(&mut du, lk.tk);
        let id = s(&card, "id").to_string();
        let ok = id == "load_balance_ok";
        let ink = if ok { p.ok } else { p.ink };
        let done = t.is_done(&id);
        let btn = control_h(lk.base);
        let why = t.dismissed.get(&id).cloned();
        let mut hit = "";
        let out = egui::ScrollArea::both().id_salt("an_detail").auto_shrink(false).show(&mut du, |ui| {
            let scope: [(&str, bool, &str); 3] = [
                ("Apply cursors", true, "Place C1–C2 on the recommended window and zoom the timeline"),
                ("Show on timeline", true, "Jump to Timeline Evidence for the selected finding (does not change Scope or Filters)"),
                (
                    "Open Statistics",
                    an::finding_section(&id).is_some(),
                    if an::finding_section(&id).is_some() {
                        "Open the related Statistics section (does not change Scope, Filters, or Limit to cursors)"
                    } else {
                        "No specific Statistics section is associated with this finding"
                    },
                ),
            ];
            let triage: [(&str, bool, &str); 3] = [
                (if done { "Undo" } else { "Done" }, !id.is_empty(), ""),
                (if why.is_some() { "Restore" } else { "Dismiss…" }, !id.is_empty(), ""),
                ("Add to investigation", !id.is_empty(), "Add this finding as an observation in the Investigation notebook"),
            ];
            let row_w = scope.iter().map(|b| flat_w(ui, lk, b.0) + 8.0).sum::<f32>() - 8.0;
            let w = (ui.available_width() - 4.0).max(row_w);
            let x = ui.cursor().left() + 2.0;
            let text = |ui: &mut Ui, s: &str, f: FontId, c: Color32| {
                para(ui, x, w, s, f, c);
                ui.add_space(10.0);
            };
            let rule = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, 1.0), Sense::hover());
                ui.painter().rect_filled(r.shrink2(Vec2::new(2.0, 0.0)), 0.0, p.border);
                ui.add_space(12.0);
            };
            text(ui, &format!("{}{}", self.prefix(&card, "  "), title_of(&card)), bld((lk.base * 1.15).round()), ink);
            let body = [s(&card, "why_it_matters"), s(&card, "text")].into_iter().find(|t| !t.is_empty());
            if let Some(b) = body {
                text(ui, b, reg(lk.base), ink);
            }
            for (label, key, f, c) in [
                ("Evidence strength: ", "evidence_strength_label", reg(lk.base), p.muted),
                ("Evidence: ", "evidence_text", FontId::monospace((lk.base * 0.95).round()), p.muted),
                ("Check next: ", "check_next", reg(lk.base), p.muted),
            ] {
                if !s(&card, key).is_empty() {
                    text(ui, &format!("{label}{}", s(&card, key)), f, c);
                }
            }
            if let Some(why) = why.as_ref().filter(|w| !w.trim().is_empty()) {
                text(ui, &format!("Dismissed: {}", why.trim()), reg(lk.base), p.muted);
            }
            rule(ui);
            para(ui, x, w, &hint, reg(lk.base), p.muted);
            ui.add_space(10.0);
            let mut buttons = |ui: &mut Ui, items: &[(&'static str, bool, &str)]| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, btn), Sense::hover());
                let mut x = r.left() + 2.0;
                for (label, on, tip) in items {
                    let b = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(flat_w(ui, lk, label), btn));
                    let resp = flat(ui, lk, b, label, *on);
                    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(*tip) };
                    mark(ui, label, b);
                    if resp.clicked() {
                        hit = label;
                    }
                    x = b.right() + 8.0;
                }
            };
            buttons(ui, &scope);
            ui.add_space(12.0);
            rule(ui);
            buttons(ui, &triage);
        });
        qt_scroll_bars(&du, &out, lk.tk);
        match hit {
            "Apply cursors" => ev.push(AnEvent::Scope(card)),
            "Show on timeline" => ev.push(AnEvent::Evidence(card)),
            "Open Statistics" => ev.extend(an::finding_section(&id).map(AnEvent::Statistics)),
            "Add to investigation" => ev.push(AnEvent::AddToInvestigation(card)),
            "Done" | "Undo" => self.toggle_done(t),
            "Dismiss…" | "Restore" => self.toggle_dismiss(t),
            _ => {}
        }
    }

    // ------------------------------------------------------------ footer

    fn footer(&mut self, ui: &mut Ui, lk: &Look, r: Rect, ai_enabled: bool, ev: &mut Vec<AnEvent>) {
        let at = |ui: &Ui, x: f32, s: &str| Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(flat_w(ui, lk, s), r.height()));
        let ask = at(ui, r.left(), "Ask AI ▾");
        let tip = if ai_enabled { "Ask AI about findings" } else { "Enable AI Assistant in Settings → AI" };
        let resp = flat(ui, lk, ask, "Ask AI ▾", true);
        mark(ui, "ask", ask);
        let mut picked: Option<(&'static str, &'static str)> = None;
        menu(&resp, lk, "Ask AI ▾", |ui| {
            let items = [("Query findings…", "findings"), ("Investigate…", "investigate"), ("Verify…", "verify"), ("Explain", ""), ("Auto investigate…", "auto_investigate")];
            let w = items.iter().map(|i| adv(ui, i.0, &reg(lk.base))).fold(0.0, f32::max).ceil() + 40.0;
            for (label, template) in items {
                let sub = template.is_empty();
                let r = menu_item(ui, lk, label, true, w, sub);
                mark(ui, label, r.rect);
                if !sub {
                    if r.clicked() {
                        picked = Some((template, ""));
                    }
                    continue;
                }
                menu_frame(ui, lk);
                egui::containers::menu::SubMenu::new().show(ui, &r, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let levels = [("Quick", "quick"), ("Technical", "technical"), ("Deep", "deep")];
                    let w = levels.iter().map(|i| adv(ui, i.0, &reg(lk.base))).fold(0.0, f32::max).ceil() + 26.0;
                    for (label, level) in levels {
                        let r = menu_item(ui, lk, label, true, w, false);
                        mark(ui, label, r.rect);
                        if r.clicked() {
                            picked = Some(("explain_finding", level));
                        }
                    }
                });
            }
        });
        if !egui::Popup::is_any_open(ui.ctx()) {
            resp.on_hover_text(tip);
        }
        if let Some((template, level)) = picked {
            egui::Popup::close_all(ui.ctx());
            let one = matches!(template, "verify" | "auto_investigate" | "explain_finding");
            ev.push(AnEvent::Ask { template, finding: if one { self.selected_id() } else { String::new() }, level });
        }

        let more = at(ui, ask.right() + 8.0, "More ▾");
        let resp = flat(ui, lk, more, "More ▾", true);
        mark(ui, "more", more);
        let mut picked = 0;
        menu(&resp, lk, "More ▾", |ui| {
            let items = ["Save recipe…", "Story…", "Save as text…", "Export Evidence Pack…"];
            let w = items.iter().map(|i| adv(ui, i, &reg(lk.base))).fold(0.0, f32::max).ceil() + 26.0;
            for (i, label) in items.into_iter().enumerate() {
                let on = i < 3 || !self.stale;
                let r = menu_item(ui, lk, label, on, w, false);
                mark(ui, label, r.rect);
                let r = match (i, on) {
                    (3, true) => r.on_hover_text("Export current Analysis Findings with the portable session and analysis context"),
                    (3, false) => r.on_hover_text("Recalculate with current context before exporting"),
                    _ => r,
                };
                if r.clicked() {
                    picked = i + 1;
                }
            }
        });
        if !egui::Popup::is_any_open(ui.ctx()) {
            resp.on_hover_text("Save or export findings");
        }
        if picked > 0 {
            egui::Popup::close_all(ui.ctx());
        }
        match picked {
            1 => self.prompt = Prompt::Recipe("Analysis recipe".into()),
            2 => ev.push(AnEvent::SaveStory),
            3 => ev.push(AnEvent::SaveText),
            4 => ev.push(AnEvent::ExportPack),
            _ => {}
        }

        let w = flat_w(ui, lk, "Close");
        let b = at(ui, r.right() - w, "Close");
        mark(ui, "close", b);
        if flat(ui, lk, b, "Close", true).clicked() {
            self.open = false;
        }
    }
}

/// The sign of how bad a finding is, and its colour.
fn severity(card: &Value, lk: &Look) -> (&'static str, Color32) {
    match s(card, "severity") {
        "error" => ("!", lk.tk.sem_err),
        "warning" => ("!", lk.tk.sem_warn),
        _ if s(card, "id") == "load_balance_ok" => ("✓", lk.tk.sem_ok),
        _ => ("i", lk.tk.accent_ui),
    }
}

/// A round badge around `c`.
fn pill(ui: &Ui, c: Pos2, sign: &str, fill: Color32) {
    ui.painter().circle_filled(c, 8.0, fill);
    let ink = Stroke::new(1.8, text_on(fill));
    if sign == "✓" {
        let tick = [Vec2::new(-3.4, 0.2), Vec2::new(-1.0, 2.6), Vec2::new(3.6, -2.4)].map(|v| c + v);
        ui.painter().add(egui::Shape::line(tick.to_vec(), ink));
        return;
    }
    // "!", or upside down "i".
    let k = if sign == "!" { 1.0 } else { -1.0 };
    ui.painter().line_segment([c + Vec2::new(0.0, -4.2 * k), c + Vec2::new(0.0, 0.9 * k)], ink);
    ui.painter().circle_filled(c + Vec2::new(0.0, 3.8 * k), 1.1, ink.color);
}

/// `category · evidence strength · where it is in the triage`
fn meta(card: &Value, t: &Triage) -> String {
    let state = match t.queue(s(card, "id")) {
        Queue::Dismissed => "dismissed",
        _ if t.is_done(s(card, "id")) => "done",
        Queue::Case => "in case",
        _ => "",
    };
    [s(card, "category"), s(card, "evidence_strength_label"), state].into_iter().filter(|b| !b.is_empty()).collect::<Vec<_>>().join(" · ")
}

// ---------------------------------------------------------------- widgets

/// *text* with its lines broken where Qt breaks them: at a space, and after
/// a `/`, `-` or dash that a letter follows (egui breaks at spaces only).
fn qt_lines(text: &str, w: f32, width: impl Fn(&str) -> f32) -> String {
    let mut out = String::new();
    for para in text.split('\n') {
        if !out.is_empty() {
            out.push('\n');
        }
        let mut line = String::new();
        let mut word = String::new();
        let mut chars = para.chars().peekable();
        while let Some(ch) = chars.next() {
            word.push(ch);
            let next = chars.peek().copied();
            let ends = match ch {
                ' ' => next.is_some_and(|n| n != ' '),
                '/' | '-' | '–' => next.is_some_and(char::is_alphabetic) && word.chars().count() > 1,
                '—' => next.is_some_and(|n| n != ' '),
                _ => next.is_none(),
            };
            if !ends && next.is_some() {
                continue;
            }
            let joined = format!("{line}{word}");
            if !line.is_empty() && width(joined.trim_end()) > w {
                out.push_str(line.trim_end());
                out.push('\n');
                line = std::mem::take(&mut word);
            } else {
                line = joined;
                word.clear();
            }
        }
        out.push_str(&line);
    }
    out
}

/// A word-wrapped label whose text can be selected with the mouse.
fn para(ui: &mut Ui, x: f32, w: f32, text: &str, f: FontId, c: Color32) {
    let row = ui.ctx().fonts_mut(|fo| fo.row_height(&f));
    let line_h = (row - 0.01).ceil();
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat { font_id: f.clone(), color: c, line_height: Some(line_h), ..Default::default() };
    job.append(&qt_lines(text, w, |s| adv(ui, s, &f)), 0.0, format);
    job.wrap.max_width = f32::INFINITY;
    let g = ui.painter().layout_job(job);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, g.size().y.round()), Sense::hover());
    let r = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(w, r.height()));
    let id = ui.scope_id().with(("an_text", (r.top() - ui.max_rect().top()).round() as i32));
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let dy = ((line_h - row) / 2.0).max(0.0);
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, r.min - Vec2::new(0.0, dy), g, c, Stroke::NONE);
}

fn flat_w(ui: &Ui, lk: &Look, label: &str) -> f32 {
    let menu = label.ends_with('▾');
    adv(ui, label.trim_end_matches(" ▾"), &semi(lk.base)).ceil() + 28.0 + if menu { 16.0 } else { 0.0 }
}

/// A button; "Open Statistics" is the main one, and "▾" the arrow of a menu.
fn flat(ui: &mut Ui, lk: &Look, r: Rect, label: &str, on: bool) -> egui::Response {
    let id = ui.scope_id().with(("an_btn", label));
    let Some(name) = label.strip_suffix(" ▾") else {
        return if label == "Open Statistics" { qprimary_at(ui, lk.tk, lk.base, r, label, on, id) } else { qbtn_at(ui, lk.tk, lk.base, r, label, on, id) };
    };
    menu_btn_at(ui, lk.tk, lk.base, r, name, on, id)
}

/// A menu below *resp*.
fn menu(resp: &egui::Response, lk: &Look, name: &str, add: impl FnOnce(&mut Ui)) {
    if !name.is_empty() && lk.hold == name {
        egui::Popup::open_id(&resp.ctx, egui::Popup::default_response_id(resp));
    }
    let frame = crate::notebook_dialog::menu_frame(&resp.ctx, lk.tk);
    egui::Popup::menu(resp).frame(frame).gap(4.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        add(ui)
    });
}

/// The same look for a submenu, which takes it from its parent's style.
fn menu_frame(ui: &mut Ui, lk: &Look) {
    ui.spacing_mut().menu_margin = egui::Margin::same(5);
    let v = ui.visuals_mut();
    v.window_fill = lk.tk.menu_bg;
    v.window_stroke = Stroke::new(1.0, lk.tk.sep);
    v.menu_corner_radius = R_LG.into();
}

fn menu_item(ui: &mut Ui, lk: &Look, text: &str, on: bool, w: f32, sub: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, row_h(lk.base) + 2.0), if on { Sense::click() } else { Sense::hover() });
    if on && resp.hovered() {
        ui.painter().rect_filled(r, R_SM, lk.tk.hover);
    }
    text_at(ui, r.with_min_x(r.left() + 10.0), text, reg(lk.base), if on { lk.p.ink } else { lk.tk.tb_disabled });
    if sub {
        chevron(ui.painter(), Pos2::new(r.right() - 12.0, r.center().y), 9.0, 0.75, lk.p.muted);
    }
    resp
}

/// A combo box; returns a newly picked row.
fn combo(ui: &mut Ui, lk: &Look, r: Rect, items: &[String], sel: Option<usize>, name: &str) -> Option<usize> {
    let (_, picked) = crate::form::combo_at(ui, lk.tk, lk.base, r, name, items, sel);
    picked.filter(|i| Some(*i) != sel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_where_qt_breaks_them() {
        let w = |s: &str| s.chars().count() as f32;
        assert_eq!(qt_lines("one two three", 8.0, w), "one two\nthree");
        assert_eq!(qt_lines("CS[12] (Max/Avg=6.2, n=7)", 13.0, w), "CS[12] (Max/\nAvg=6.2, n=7)");
        assert_eq!(qt_lines("rate 1/2 of it", 7.0, w), "rate\n1/2 of\nit");
        assert_eq!(qt_lines("a\n\nb", 5.0, w), "a\n\nb");
        assert_eq!(qt_lines("averylongword x", 5.0, w), "averylongword\nx");
    }
}
