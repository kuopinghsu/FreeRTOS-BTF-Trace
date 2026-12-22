//! The Analysis Findings window (`stats._AnalysisFindingsDialog`): a triage
//! queue of the findings on the left, the selected one on the right. What it
//! asks the app to do is in [`AnEvent`]; `analysis_host.rs` does it.
//!
//! Sizes are Qt's, measured with `tools/analysis_render.py` at 960 × 600.
use crate::compare_dialog::{qt_fm, qt_line_h, qt_text};
use crate::notebook_dialog::{adv, bld, check_box_at, qinput_dialog, qt_scroll_bars, qt_scroll_style, reg, semi, text_at, TITLE_H};
use crate::theme::Tokens;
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
const BTN_H: f32 = 32.0;

fn s<'a>(f: &'a Value, k: &str) -> &'a str {
    f[k].as_str().unwrap_or("").trim()
}

fn title_of(f: &Value) -> &str {
    [s(f, "observation"), s(f, "title")].into_iter().find(|t| !t.is_empty()).unwrap_or("Finding")
}

/// The window's own colours (`_palette`, `_ci_chrome_colors`).
struct Pal {
    muted: Color32,
    ink: Color32,
    border: Color32,
    err: Color32,
    warn: Color32,
    ok: Color32,
    combo_bg: Color32,
    combo_text: Color32,
    combo_border: Color32,
    menu_bg: Color32,
    list: Color32,
}

fn pal(dark: bool) -> Pal {
    let h = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let c = if dark {
        [0x9a9a9a, 0xc5d0dc, 0x3a4658, 0xe74c3c, 0xe67e22, 0x7dcea0, 0x2D2D2D, 0xD4D4D4, 0x555555, 0x252526, 0x121212]
    } else {
        [0x555555, 0x1E1E1E, 0xC0C0C0, 0xc0392b, 0x9a4d00, 0x166534, 0xFFFFFF, 0x1E1E1E, 0xAAAAAA, 0xFFFFFF, 0xFFFFFF]
    };
    let [muted, ink, border, err, warn, ok, combo_bg, combo_text, combo_border, menu_bg, list] = c.map(h);
    Pal { muted, ink, border, err, warn, ok, combo_bg, combo_text, combo_border, menu_bg, list }
}

/// `rgba(127, 127, 127, a)`
fn grey(a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(127, 127, 127, (a * 255.0).round() as u8)
}

struct Look<'a> {
    tk: &'a Tokens,
    p: Pal,
    /// Text size of the window, and of its filter row.
    base: f32,
    small: f32,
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

    pub fn show(&mut self, ctx: &egui::Context, tk: &Tokens, base: f32, ui_pt: f32, ai_enabled: bool, t: &mut Triage) -> Vec<AnEvent> {
        let mut ev = vec![];
        let lk = Look { tk, p: pal(tk.dark), base, small: (12.0 * ui_pt / 8.0).round().max(10.0), hold: self.test_menu.clone() };
        let mut open = true;
        let client = Vec2::new(960.0, 600.0);
        // The title bar's height is only known once it was drawn: `title_fix`.
        let size = client + Vec2::new(2.0, TITLE_H + self.title_fix + 1.0);
        let id = egui::Id::unique("analysis_findings_dialog");
        crate::win::activate(ctx, egui::Order::Middle, id, false);
        let esc = matches!(self.prompt, Prompt::None) && crate::win::esc(ctx, id);
        let mut win = egui::Window::new(format!("Analysis Findings{}", self.data.scope_title))
            .id(id)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .fade_in(false)
            .fade_out(false)
            .frame(egui::Frame::window(&ctx.global_style()).fill(tk.win_bg).inner_margin(0))
            .default_size(size)
            .min_size(Vec2::new(900.0, 480.0).min(ctx.content_rect().size() - Vec2::new(40.0, 60.0)));
        if self.reposition {
            let sr = ctx.content_rect();
            let sz = Vec2::new(size.x.min(sr.width() - 40.0), size.y.min(sr.height() - 60.0));
            let o = crate::win::opening(ctx, egui::Order::Middle, id, "Analysis Findings", None, sz);
            self.title_checked |= o.resized || sz.y < size.y;
            win = o.apply(win);
            self.reposition = false;
            ctx.request_repaint();
        }
        let mut client_h = None;
        let shown = win.show(ctx, |ui| {
            let top = ui.max_rect().top();
            let pad = top.ceil() - top;
            if pad > 0.01 {
                ui.add_space(pad);
            }
            let full = ui.max_rect();
            let c = Rect::from_min_max(Pos2::new(full.left().round(), full.top() + pad), full.max);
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
        let (x0, x1) = (c.left() + 16.0, c.right() - 16.0);
        let line = |ui: &Ui, y: f32| ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 1.0)), 0.0, lk.p.border);
        let lh = qt_line_h(ui, lk.base);

        // Context chips, then "Recalculate with current context".
        let mut y = c.top() + 16.0;
        let mut x = x0;
        let h = lh + if self.stale { 6.0 } else { 4.0 };
        for text in self.data.context.lines() {
            let w = adv(ui, &text, &reg(lk.base)).ceil() + 16.0;
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            ui.painter().rect_filled(r, 4.0, grey(0.12));
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, &text, reg(lk.base), lk.p.muted);
            x = r.right() + 6.0;
        }
        if self.stale {
            let text = "Recalculate with current context";
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(adv(ui, text, &reg(lk.base)).ceil() + 18.0, h));
            let resp = ui.interact(r, ui.scope_id().with("an_recalc"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let fill = if resp.hovered() { Color32::from_rgba_unmultiplied(200, 122, 18, 36) } else { Color32::TRANSPARENT };
            ui.painter().rect(r.shrink(0.5), 3.5, fill, Stroke::new(1.0, lk.p.warn), StrokeKind::Middle);
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, text, reg(lk.base), lk.p.warn);
            mark(ui, "recalc", r);
            if resp.clicked() {
                ev.push(AnEvent::Recalculate);
            }
        }
        y += h + 13.0;
        line(ui, y - 0.0);
        y += 8.0 + 0.0;

        // Queues.
        let mut x = x0;
        let h = lh + 10.0;
        for (i, (q, name)) in QUEUES.into_iter().enumerate() {
            let text = format!("{name} ({})", self.counts[i]);
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(adv(ui, &text, &reg(lk.base)).ceil() + 22.0, h));
            let resp = ui.interact(r, ui.scope_id().with(("an_queue", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let on = self.queue == q;
            let (edge, fill) = if on { (lk.p.ink, grey(0.16)) } else { (lk.p.border, Color32::TRANSPARENT) };
            ui.painter().rect(r.shrink(0.5), 8.5, fill, Stroke::new(1.0, edge), StrokeKind::Middle);
            let col = if on || resp.hovered() { lk.p.ink } else { lk.p.muted };
            qt_text(ui, ui.painter(), r.center().x, r, Align::Center, &text, reg(lk.base), col);
            mark(ui, &format!("queue:{name}"), r);
            if resp.clicked() && !on {
                self.queue = q;
                self.rebuild(t);
            }
            x = r.right() + 6.0;
        }
        y += h + 11.0;

        self.filters(ui, lk, Pos2::new(x0, y), t);
        y += 34.0;

        // Footer.
        let foot = c.bottom() - 16.0 - BTN_H;
        self.footer(ui, lk, Rect::from_min_max(Pos2::new(x0, foot), Pos2::new(x1, foot + BTN_H)), ai_enabled, ev);
        line(ui, foot - 8.0);

        // List | details.
        let work = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, (foot - 15.0).max(y + 60.0)));
        let left = self.divider(ui, work, ev);
        let list = Rect::from_min_max(work.min, Pos2::new(work.left() + left, work.bottom()));
        let detail = Rect::from_min_max(Pos2::new(list.right() + 8.0, work.top()), work.max);
        self.list(ui, lk, list, t);
        self.detail(ui, lk, detail, t, ev);
    }

    fn filters(&mut self, ui: &mut Ui, lk: &Look, at: Pos2, t: &Triage) {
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
            ("Severity", 108.0, named(&[("error", "Critical"), ("warning", "Warning"), ("info", "Info")])),
            ("Evidence", 108.0, named(&[("direct", "Direct"), ("derived", "Derived"), ("estimated", "Estimated")])),
            ("Category", 108.0, all(cats.iter().map(|c| (*c, title(c))).collect())),
            ("Sort", 136.0, Sort::ALL.iter().map(|s| ("", s.label().to_string())).collect()),
        ];
        let mut x = at.x;
        let mut changed = false;
        for (i, (label, w, items)) in menus.into_iter().enumerate() {
            let lw = adv(ui, label, &reg(lk.small)).ceil() + 6.0;
            text_at(ui, Rect::from_min_size(at + Vec2::new(x - at.x, 3.0), Vec2::new(lw, 15.0)), label, reg(lk.small), lk.p.muted);
            x += lw + 8.0;
            let r = Rect::from_min_size(Pos2::new(x, at.y), Vec2::new(w, 22.0));
            let names: Vec<&str> = items.iter().map(|i| i.1.as_str()).collect();
            let now = match i {
                0 => &self.filter.severity,
                1 => &self.filter.evidence,
                2 => &self.filter.category,
                _ => "",
            };
            let sel = if i == 3 { Sort::ALL.iter().position(|s| *s == self.sort) } else { items.iter().position(|(k, _)| *k == now) };
            if let Some(n) = combo(ui, lk, r, &names, sel.unwrap_or(0), label) {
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
            x = r.right() + 8.0;
        }
        x -= 2.0;
        let text = "Group incidents";
        let r = Rect::from_min_size(Pos2::new(x, at.y + 2.0), Vec2::new(adv(ui, text, &reg(lk.base)).ceil() + 20.0, 18.0));
        let resp = ui.interact(r, ui.scope_id().with("an_group"), Sense::click());
        check_box_at(ui, lk.tk, r.min, self.group);
        text_at(ui, r.with_min_x(r.left() + 20.0), text, reg(lk.base), lk.p.muted);
        mark(ui, "group", r);
        if resp.clicked() {
            self.group = !self.group;
            changed = true;
        }
        if changed {
            self.rebuild(t);
        }
    }

    /// The divider between the list and the details; returns the list's width.
    fn divider(&mut self, ui: &mut Ui, work: Rect, ev: &mut Vec<AnEvent>) -> f32 {
        let total = work.width() - 8.0;
        let fit = |l: f32| l.min(total - 200.0).max(160.0);
        let mut left = match self.left {
            // A larger window gives the list two fifths of what it gains.
            Some((l, of)) => fit(l + (total - of) * 0.4),
            None => {
                let (a, b) = self.split.filter(|s| s.0 + s.1 > 0.0).unwrap_or((360.0, 560.0));
                fit((total * a / (a + b)).floor())
            }
        };
        let r = Rect::from_min_size(Pos2::new(work.left() + left, work.top()), Vec2::new(8.0, work.height()));
        let resp = ui.interact(r, ui.scope_id().with("an_split"), Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        if resp.hovered() || resp.dragged() {
            let bar = Rect::from_center_size(r.center(), Vec2::new(2.0, r.height()));
            ui.painter().rect_filled(bar, 0.0, Color32::from_rgba_unmultiplied(0x4C, 0x8B, 0xF5, 150));
        }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                left = fit((p.x - work.left() - 4.0).round());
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
        ui.painter().rect(r.shrink(0.5), 5.5, p.list, Stroke::new(1.0, lk.tk.control_border), StrokeKind::Middle);
        let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(5.0)).layout(Layout::top_down(Align::Min)));
        qt_scroll_style(&mut lu, lk.tk);
        let fm_h = qt_fm(&lu, &reg(lk.base)).1;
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
                    Row::Header { .. } => fm_h + 16.0,
                    Row::Finding { card, .. } => fm_h * if meta(card, t).is_empty() { 1.0 } else { 2.0 } + 14.0,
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
                    ui.painter().rect_filled(item, 4.0, Color32::from_rgba_unmultiplied(52, 152, 219, 41));
                } else if resp.hovered() {
                    ui.painter().rect_filled(item, 4.0, grey(0.10));
                }
                let r = item.shrink2(Vec2::new(6.0, 2.0));
                match row {
                    Row::Header { id, label, count } => {
                        ui.painter().rect(r.shrink(0.5), 5.5, grey(0.10), Stroke::new(1.0, grey(0.28)), StrokeKind::Middle);
                        let mark_s = if self.collapsed.contains(id) { "▸" } else { "▾" };
                        text_at(ui, r.with_min_x(r.left() + 11.0), mark_s, semi(lk.base), p.ink);
                        text_at(ui, r.with_min_x(r.left() + 27.0), label, semi(lk.base), p.ink);
                        qt_text(ui, ui.painter(), r.right() - 11.0, r, Align::Max, &format!("{count} related"), reg(lk.base), p.muted);
                        mark(ui, id, item);
                    }
                    Row::Finding { card, incident } => {
                        self.finding_row(ui, lk, r, card, !incident.is_empty(), t);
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

    fn finding_row(&self, ui: &Ui, lk: &Look, r: Rect, card: &Value, in_group: bool, t: &Triage) {
        let p = &lk.p;
        let ok = s(card, "id") == "load_balance_ok";
        let (badge, stripe) = match s(card, "severity") {
            "error" => ("✕", p.err),
            "warning" => ("⚠", p.warn),
            _ if ok => ("↓", p.ok),
            _ => ("○", Color32::TRANSPARENT),
        };
        let x = r.left() + if in_group { 20.0 } else { 6.0 };
        let (top, h) = (r.top() + 4.0, r.height() - 8.0);
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(x, top), Vec2::new(2.0, h)), 0.0, stripe);
        // Qt cuts a long title at the edge of its label.
        let text = Rect::from_min_max(Pos2::new(x + 10.0, top + 1.0), Pos2::new(r.right() - 4.0, top + h - 1.0));
        let pa = ui.painter().with_clip_rect(text.expand2(Vec2::new(0.0, 4.0)).intersect(ui.clip_rect()));
        let meta = meta(card, t);
        let line_h = if meta.is_empty() { text.height() } else { (text.height() - 2.0) / 2.0 };
        let line = |i: f32| Rect::from_min_size(text.min + Vec2::new(0.0, i * (line_h + 2.0)), Vec2::new(text.width(), line_h));
        let head = format!("{badge}  {}{}", self.prefix(card, " "), title_of(card));
        qt_text(ui, &pa, text.left(), line(0.0), Align::Min, &head, semi(lk.base), if ok { p.ok } else { p.ink });
        if !meta.is_empty() {
            qt_text(ui, &pa, text.left(), line(1.0), Align::Min, &meta, reg(lk.base), p.muted);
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
                ui.add_space(8.0);
            };
            let rule = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, 1.0), Sense::hover());
                ui.painter().rect_filled(r.shrink2(Vec2::new(2.0, 0.0)), 0.0, p.border);
                ui.add_space(8.0);
            };
            text(ui, &format!("{}{}", self.prefix(&card, "  "), title_of(&card)), bld(lk.base), ink);
            let body = [s(&card, "why_it_matters"), s(&card, "text")].into_iter().find(|t| !t.is_empty());
            if let Some(b) = body {
                text(ui, b, reg(lk.base), ink);
            }
            let ask = if lk.tk.dark { Color32::from_rgb(0x8a, 0x8a, 0x8a) } else { p.muted };
            for (label, key, f, c) in [
                ("Evidence strength: ", "evidence_strength_label", reg(lk.base), p.muted),
                ("Evidence: ", "evidence_text", FontId::monospace(lk.base), p.muted),
                ("Check next: ", "check_next", reg(lk.base), ask),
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
            ui.add_space(5.0);
            let mut buttons = |ui: &mut Ui, items: &[(&'static str, bool, &str)]| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, BTN_H), Sense::hover());
                let mut x = r.left() + 2.0;
                for (label, on, tip) in items {
                    let b = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(flat_w(ui, lk, label), BTN_H));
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
            ui.add_space(7.0);
            rule(ui);
            ui.add_space(-1.0);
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
        let at = |ui: &Ui, x: f32, s: &str| Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(flat_w(ui, lk, s), BTN_H));
        let ask = at(ui, r.left(), "Ask AI ▾");
        let tip = if ai_enabled { "Ask AI about findings" } else { "Enable AI Assistant in Settings → AI" };
        let resp = flat(ui, lk, ask, "Ask AI ▾", true);
        mark(ui, "ask", ask);
        let mut picked: Option<(&'static str, &'static str)> = None;
        menu(&resp, lk, "Ask AI ▾", |ui| {
            let items = [("Query findings…", "findings"), ("Investigate…", "investigate"), ("Verify…", "verify"), ("Explain", ""), ("Auto investigate…", "auto_investigate")];
            let w = items.iter().map(|i| adv(ui, i.0, &reg(lk.small))).fold(0.0, f32::max).ceil() + 12.0;
            for (label, template) in items {
                let sub = template.is_empty();
                let r = menu_item(ui, lk, label, true, false, w, sub);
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
                    let w = levels.iter().map(|i| adv(ui, i.0, &reg(lk.small))).fold(0.0, f32::max).ceil() + 12.0;
                    for (label, level) in levels {
                        let r = menu_item(ui, lk, label, true, false, w, false);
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
            let w = items.iter().map(|i| adv(ui, i, &reg(lk.small))).fold(0.0, f32::max).ceil() + 12.0;
            for (i, label) in items.into_iter().enumerate() {
                let on = i < 3 || !self.stale;
                let r = menu_item(ui, lk, label, on, false, w, false);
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

fn flat_font(lk: &Look, label: &str) -> FontId {
    if label == "Open Statistics" { semi(lk.base) } else { reg(lk.base) }
}

fn flat_w(ui: &Ui, lk: &Look, label: &str) -> f32 {
    // Qt leaves a menu button room for an arrow of its own.
    let arrow = if label.ends_with('▾') { 9.0 } else { 0.0 };
    adv(ui, label, &flat_font(lk, label)).ceil() + 26.0 + arrow
}

/// A flat outlined button; "Open Statistics" is the blue one.
fn flat(ui: &mut Ui, lk: &Look, r: Rect, label: &str, on: bool) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("an_btn", label)), if on { Sense::click() } else { Sense::hover() });
    let blue = Color32::from_rgb(0x4a, 0x9e, 0xff);
    let primary = label == "Open Statistics";
    let fill = if resp.hovered() { grey(0.12) } else { Color32::TRANSPARENT };
    ui.painter().rect(r.shrink(0.5), 5.5, fill, Stroke::new(1.0, if primary { blue } else { lk.p.border }), StrokeKind::Middle);
    let c = match (on, primary) {
        (false, _) => lk.p.muted,
        (_, true) => blue,
        _ => lk.p.ink,
    };
    qt_text(ui, ui.painter(), r.center().x, r, Align::Center, label, flat_font(lk, label), c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A menu below *resp* with the Inspector's pull-down look.
fn menu(resp: &egui::Response, lk: &Look, name: &str, add: impl FnOnce(&mut Ui)) {
    if !name.is_empty() && lk.hold == name {
        egui::Popup::open_id(&resp.ctx, egui::Popup::default_response_id(resp));
    }
    let frame = egui::Frame::new().fill(lk.p.menu_bg).stroke(Stroke::new(1.0, lk.p.combo_border)).corner_radius(8).inner_margin(2);
    egui::Popup::menu(resp).frame(frame).gap(0.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        add(ui)
    });
}

/// The same look for a submenu, which takes it from its parent's style.
fn menu_frame(ui: &mut Ui, lk: &Look) {
    ui.spacing_mut().menu_margin = egui::Margin::same(2);
    let v = ui.visuals_mut();
    v.window_fill = lk.p.menu_bg;
    v.window_stroke = Stroke::new(1.0, lk.p.combo_border);
    v.menu_corner_radius = 8.into();
    v.popup_shadow = egui::Shadow::NONE;
}

fn menu_item(ui: &mut Ui, lk: &Look, text: &str, on: bool, cur: bool, w: f32, sub: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), if on { Sense::click() } else { Sense::hover() });
    let hot = on && (cur || resp.hovered());
    if hot {
        ui.painter().rect_filled(r, 4.0, lk.tk.accent);
    }
    let c = if !on {
        Color32::from_rgb(0x88, 0x88, 0x88)
    } else if hot {
        Color32::WHITE
    } else {
        lk.p.combo_text
    };
    text_at(ui, r.with_min_x(r.left() + 6.0), text, reg(lk.small), c);
    if sub {
        let (x, y) = (r.right() - 11.0, r.center().y);
        let pts = vec![Pos2::new(x - 4.0, y - 7.0), Pos2::new(x + 3.0, y), Pos2::new(x - 4.0, y + 7.0)];
        ui.painter().add(egui::Shape::line(pts, Stroke::new(1.8, c)));
    }
    resp
}

/// `_CiComboBox`: 22 px high, its list a menu; returns a newly picked row.
fn combo(ui: &mut Ui, lk: &Look, r: Rect, items: &[&str], sel: usize, name: &str) -> Option<usize> {
    let resp = ui.interact(r, ui.scope_id().with(("an_combo", name)), Sense::click());
    let pa = ui.painter();
    let edge = Stroke::new(1.0, lk.p.combo_border);
    pa.rect(r.shrink(0.5), 3.5, lk.p.combo_bg, edge, StrokeKind::Middle);
    pa.vline(r.right() - 17.5, r.shrink(1.0).y_range(), edge);
    crate::corridor::chevron(pa, Pos2::new(r.right() - 9.0, r.center().y), false, lk.p.combo_text);
    let text = Rect::from_min_max(Pos2::new(r.left() + 7.0, r.top()), Pos2::new(r.right() - 18.0, r.bottom()));
    let clip = pa.with_clip_rect(text.intersect(ui.clip_rect()));
    qt_text(ui, &clip, text.left(), text, Align::Min, items.get(sel).unwrap_or(&""), reg(lk.small), lk.p.combo_text);
    let mut picked = None;
    menu(&resp, lk, name, |ui| {
        let w = items.iter().map(|i| adv(ui, i, &reg(lk.small))).fold(0.0, f32::max).ceil() + 12.0;
        let w = w.max(r.width() - 6.0);
        let over = ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, Vec2::new(w, 26.0 * items.len() as f32)));
        for (i, text) in items.iter().enumerate() {
            let it = menu_item(ui, lk, text, true, i == sel && !over, w, false);
            mark(ui, &format!("{name}/{text}"), it.rect);
            if it.clicked() {
                picked = Some(i);
            }
        }
    });
    if picked.is_some() {
        egui::Popup::close_all(ui.ctx());
    }
    picked.filter(|i| *i != sel)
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
