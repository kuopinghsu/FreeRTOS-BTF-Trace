//! Windows over the main window, driven through the whole app without a
//! screen: only the front one gets the wheel, presses and keys, and every
//! one can be moved and resized.

use super::*;
use egui::{Event, Id, PointerButton, RawInput};

const SCREEN: Vec2 = Vec2::new(1800.0, 1100.0);

struct T {
    ctx: egui::Context,
    app: BtfApp,
    frame: eframe::Frame,
    time: f64,
    screen: Vec2,
    /// What the last frame drew.
    drawn: Vec<egui::Shape>,
    clipped: Vec<egui::epaint::ClippedShape>,
    textures: crate::raster::Textures,
    /// Pixels per point.
    ppp: f32,
    /// What went to the clipboard.
    copied: Vec<String>,
    /// How long the window may rest after the last frame.
    rest: Duration,
}

/// What a wheel, press or key could change in the main window.
#[derive(Debug, PartialEq)]
struct Main {
    t0: f64,
    tpp: f64,
    scroll_y: f32,
    cursors: Vec<i64>,
    label_width: f32,
    grid: bool,
    tab: usize,
}

impl T {
    /// The app with `n` tabs open, zoomed in so that it can pan and zoom.
    fn new(n: usize) -> T {
        T::at_scale(n, 1.0)
    }

    /// Just started, with the settings file as it is.
    fn fresh() -> T {
        let ctx = egui::Context::default();
        let app = BtfApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        T { ctx, app, frame: eframe::Frame::_new_kittest(), time: 0.0, screen: SCREEN, drawn: vec![], clipped: vec![], textures: Default::default(), ppp: 1.0, copied: vec![], rest: Duration::ZERO }
    }

    fn at_scale(n: usize, ppp: f32) -> T {
        let mut t = T { ppp, ..T::fresh() };
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata");
        for name in ["example-4cores.btf.gz", "example-2cores.btf.gz"].iter().take(n) {
            t.app.open_file(format!("{dir}/{name}"));
        }
        for _ in 0..2000 {
            t.run(vec![]);
            if t.app.tabs.len() == n {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(t.app.tabs.len(), n, "traces did not load");
        t.app.active = 0;
        t.settle(3);
        let d = t.app.doc_mut().unwrap();
        d.zoom_center(20.0);
        t.settle(3);
        t
    }

    fn run(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.ppp);
        eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut input);
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut out = self.ctx.clone().run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        self.rest = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        self.textures.update(&out.textures_delta);
        out.textures_delta.clear();
        self.clipped = out.shapes.clone();
        self.copied.extend(out.platform_output.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(s) = c { Some(s.clone()) } else { None }));
        fn flat(s: egui::Shape, to: &mut Vec<egui::Shape>) {
            match s {
                egui::Shape::Vec(v) => v.into_iter().for_each(|s| flat(s, to)),
                s => to.push(s),
            }
        }
        self.drawn.clear();
        for s in out.shapes {
            flat(s.shape, &mut self.drawn);
        }
    }

    /// Saves the part `r` of the last frame as a picture.
    fn picture(&self, r: Rect, name: &str) {
        let meshes = self.ctx.tessellate(self.clipped.clone(), self.ppp);
        let dir = std::env::var("BTF_VIEWER_PICTURES").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned());
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        crate::raster::save(&self.textures.paint(&meshes, r, self.ppp), &path).unwrap();
        println!("{}", path.display());
    }

    /// Where the last frame drew `text`, the topmost one.
    fn text(&self, text: &str) -> Option<Pos2> {
        self.drawn.iter().rev().find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == text => {
                // Inside a sentence, the galley starts where the line does.
                let mut r = t.galley.rect;
                if let [row] = &t.galley.rows[..] {
                    r.min.x = row.glyphs.first().map_or(r.min.x, |g| row.pos.x + g.pos.x);
                }
                Some(r.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
    }

    /// Where `text` is in a longer one.
    fn part(&self, text: &str) -> Option<Pos2> {
        self.drawn.iter().rev().find_map(|s| {
            let egui::Shape::Text(t) = s else { return None };
            let all = t.galley.text();
            let from = all[..all.find(text)?].chars().count();
            let place = |n: usize| t.pos + t.galley.pos_from_cursor(egui::text::CCursor::new(n)).center().to_vec2();
            let (a, b) = (place(from), place(from + text.chars().count()));
            Some(if a.y == b.y { a + (b - a) / 2.0 } else { a + Vec2::new(4.0, 0.0) })
        })
    }

    fn click_text(&mut self, text: &str) {
        let at = self.text(text).unwrap_or_else(|| panic!("{text:?} is not on screen"));
        self.click(at);
    }

    /// The x of every incident marker drawn.
    fn incident_lines(&self) -> std::collections::BTreeSet<i32> {
        let x = |s: &egui::Shape| match s {
            egui::Shape::LineSegment { points, stroke } if stroke.color == hex(0xC084FC) => Some((points[0].x * 10.0) as i32),
            _ => None,
        };
        self.drawn.iter().filter_map(x).collect()
    }

    fn settle(&mut self, n: usize) {
        for _ in 0..n {
            self.run(vec![]);
        }
    }

    fn main(&self) -> Main {
        let d = self.app.doc().unwrap();
        Main {
            t0: d.t0,
            tpp: d.tpp,
            scroll_y: d.scroll_y,
            cursors: d.cursors.clone(),
            label_width: d.label_width,
            grid: self.app.cfg.show_grid,
            tab: self.app.active,
        }
    }

    fn wheel(&mut self, at: Pos2, delta: Vec2, modifiers: Modifiers) {
        self.run(vec![Event::PointerMoved(at)]);
        let e = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel };
        self.run(vec![Event::ModifiersChanged(modifiers), e]);
        // The wheel is smoothed over some frames.
        self.settle(30);
        self.run(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// Pans rows, pans time and zooms.
    fn wheel_all(&mut self, at: Pos2) {
        self.wheel(at, Vec2::new(0.0, -60.0), Modifiers::NONE);
        self.wheel(at, Vec2::new(-60.0, 0.0), Modifiers::NONE);
        self.wheel(at, Vec2::new(0.0, 60.0), Modifiers::COMMAND);
    }

    fn button(&mut self, pos: Pos2, pressed: bool, button: PointerButton) {
        self.run(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
    }

    fn drag(&mut self, from: Pos2, by: Vec2) {
        self.run(vec![Event::PointerMoved(from)]);
        self.settle(1);
        self.button(from, true, PointerButton::Primary);
        for i in 1..=5 {
            self.run(vec![Event::PointerMoved(from + by * (i as f32 / 5.0))]);
        }
        self.button(from + by, false, PointerButton::Primary);
        self.settle(3);
    }

    fn key(&mut self, key: Key) {
        self.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        self.settle(1);
    }

    /// With Ctrl (Cmd on a Mac).
    fn command(&mut self, key: Key) {
        self.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        self.settle(1);
    }

    fn click(&mut self, at: Pos2) {
        self.button(at, true, PointerButton::Primary);
        self.settle(2);
        self.button(at, false, PointerButton::Primary);
        self.settle(3);
    }

    fn open(&mut self, c: &Case) {
        (c.open)(self);
        self.settle(6);
        assert!(self.visible(c.id, c.order), "{} did not open", c.name);
    }

    /// By the close button of its title bar.
    fn close(&mut self, c: &Case) {
        let r = self.rect(c.id);
        self.click(r.right_top() + Vec2::new(-14.0, 13.0));
        assert!(!self.visible(c.id, c.order), "{} did not close", c.name);
    }

    /// The `[dialogs]` settings.
    fn places(&self) -> Vec<(String, String)> {
        self.app.rc.section("dialogs").into_iter().collect()
    }

    fn rect(&self, id: Id) -> Rect {
        self.ctx.memory(|m| m.area_rect(id)).unwrap_or(Rect::NOTHING)
    }

    fn visible(&self, id: Id, order: egui::Order) -> bool {
        self.ctx.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(order, id)))
    }

    /// A point of the timeline that `win` leaves free.
    fn free_point(&self, win: Rect) -> Pos2 {
        let tl = self.app.tl_capture.expect("timeline rect").shrink(12.0);
        [tl.left_top() + Vec2::new(300.0, 60.0), tl.left_bottom() + Vec2::new(300.0, 0.0), tl.left_bottom(), tl.left_top() + Vec2::new(0.0, 40.0)]
            .into_iter()
            .find(|q| !win.expand(12.0).contains(*q))
            .expect("the window covers the whole timeline")
    }
}

struct Case {
    name: &'static str,
    id: Id,
    order: egui::Order,
    /// `setModal(True)` in Python.
    modal: bool,
    /// Only its width can be changed.
    fixed_height: bool,
    open: fn(&mut T),
}

fn cases() -> Vec<Case> {
    use egui::Order::{Foreground, Middle};
    fn c(name: &'static str, id: Id, order: egui::Order, modal: bool, open: fn(&mut T)) -> Case {
        Case { name, id, order, modal, fixed_height: false, open }
    }
    fn u(s: &str) -> Id {
        Id::unique(s)
    }
    vec![
        c("About", u("about_dialog"), Middle, true, |t| t.app.dialog = Dialog::About),
        c("Shortcuts", u("shortcuts_dialog"), Middle, true, |t| t.app.dialog = Dialog::Shortcuts),
        c("Jump to Time", u("jump_dialog"), Middle, true, |t| t.app.dialog = Dialog::JumpToTime(String::new())),
        c("Info", Id::unique(("info_dialog", "Open Error")), Middle, true, |t| t.app.show_info("Open Error", "Failed to parse:\n/tmp/a/rather/long/path/to/a/trace.btf\n\nline 3: bad field")),
        c("Settings", u("settings_dialog"), Middle, true, |t| t.app.open_settings()),
        c("Command palette", u("command_palette"), Middle, true, |t| t.command(Key::K)),
        c("Export", u("export_dialog"), Foreground, true, |t| t.app.open_export()),
        c("Trace Compare", u("trace_compare_dialog"), Middle, true, |t| t.app.open_trace_compare()),
        c("Snapshot Editor", u("snapshot_editor_dialog"), Middle, true, |t| {
            let img = btf_core::snapshot::Image { w: 900, h: 600, px: vec![200; 900 * 600 * 4] };
            t.app.snap = Some(crate::snapshot_editor::SnapshotEditor::new(img, 1.0, SCREEN));
        }),
        c("Metrics plot", u("metrics_plot_dialog"), Middle, false, |t| {
            let key = {
                let d = t.app.doc().unwrap();
                d.trace.tasks.iter().find(|k| d.trace.seg_map_by_merge_key.get(*k).is_some_and(|v| v.len() > 3)).unwrap().clone()
            };
            t.app.open_plot("exec", &key);
        }),
        c("Corridor Inspector", u("corridor_inspector"), Middle, false, |t| t.app.open_inspector("heatmap")),
        c("Notebook", u("investigation_notebook_dialog"), Middle, false, |t| t.app.open_investigation_notebook()),
        c("Analysis Findings", u("analysis_findings_dialog"), Middle, false, |t| t.app.open_analysis()),
        c("Statistics Reference", crate::help_ref::window_id(), Middle, false, |t| t.app.open_stats_reference("health")),
    ]
}

/// The small boxes over the Notebook, the Snapshot Editor and the AI panel.
fn boxes() -> Vec<Case> {
    use egui::Order::{Foreground, Middle};
    fn nb(t: &mut T) -> &mut crate::notebook_dialog::NotebookDialog {
        if !t.visible(Id::unique("investigation_notebook_dialog"), Middle) {
            t.app.open_investigation_notebook();
            t.settle(6);
        }
        if t.app.nb.dlg.is_none() {
            t.app.open_investigation_notebook();
        }
        t.app.nb.dlg.as_mut().unwrap()
    }
    fn ai(t: &mut T, language: bool) {
        t.app.show_ai = true;
        t.app.right_tab = RightTab::Ai;
        t.settle(2);
        t.app.ai.test_open_boxes(language);
    }
    fn snap(t: &mut T) -> &mut crate::snapshot_editor::SnapshotEditor {
        if t.app.snap.is_none() {
            let img = btf_core::snapshot::Image { w: 900, h: 600, px: vec![200; 900 * 600 * 4] };
            t.app.snap = Some(crate::snapshot_editor::SnapshotEditor::new(img, 1.0, SCREEN));
            t.settle(6);
        }
        t.app.snap.as_mut().unwrap()
    }
    let c = |name, id, order, fixed_height, open| Case { name, id, order, modal: true, fixed_height, open };
    let modal = Id::unique("nb_modal");
    vec![
        c("Context details", modal.with("context"), Middle, false, |t| nb(t).test_open_context("line\n".repeat(200))),
        c("Confirm", modal.with(("confirm", "New investigation")), Middle, false, |t| nb(t).test_open_confirm_new()),
        c("New check", Id::unique(("nb_qinput", "New check")), Foreground, true, |t| nb(t).test_open_new_check()),
        c("AI language", Id::unique("ai_lang_dialog"), Middle, false, |t| ai(t, true)),
        c("AI context", Id::unique("ai_ctx_box"), Middle, false, |t| ai(t, false)),
        c("Snapshot shortcuts", Id::unique("snapshot_shortcuts"), Foreground, false, |t| snap(t).test_open_box(false)),
        c("Snapshot save error", Id::unique("snapshot_error"), Foreground, false, |t| snap(t).test_open_box(true)),
        c("Dismiss finding", Id::unique(("nb_qinput", "Dismiss finding")), Foreground, true, |t| {
            if t.app.analysis.dlg.is_none() {
                t.app.open_analysis();
                t.settle(6);
            }
            t.press("Dismiss…");
        }),
    ]
}

/// The bug: the wheel over a window also scrolled the task view behind it.
#[test]
fn only_the_front_window_gets_input() {
    for c in cases() {
        let mut t = T::new(2);
        let m0 = t.main();
        t.wheel_all(t.free_point(Rect::NOTHING));
        let m1 = t.main();
        assert!(m1.t0 != m0.t0 && m1.tpp != m0.tpp, "{}: the wheel must move the timeline when nothing is open", c.name);

        (c.open)(&mut t);
        t.settle(6);
        assert!(t.visible(c.id, c.order), "{} did not open", c.name);
        let r = t.rect(c.id);
        let tl = t.app.tl_capture.unwrap();
        let on = r.intersect(tl).center();
        assert!(tl.contains(on) && r.contains(on), "{}: {r:?} is not over the timeline {tl:?}", c.name);

        // Wheel, middle button and keys on the window.
        let m = t.main();
        t.wheel_all(on);
        assert_eq!(t.main(), m, "{}: the wheel went through the window", c.name);
        t.button(on, true, PointerButton::Middle);
        t.run(vec![Event::PointerMoved(on + Vec2::new(80.0, 0.0))]);
        t.button(on + Vec2::new(80.0, 0.0), false, PointerButton::Middle);
        assert_eq!(t.main(), m, "{}: a press went through the window", c.name);
        if c.name != "Jump to Time" {
            t.key(Key::G);
            assert_eq!(t.main(), m, "{}: a key went through the window", c.name);
        }
        assert!(t.app.doc().unwrap().hover_ns.is_none(), "{}: hover line behind the window", c.name);

        // The task view beside it: asleep behind a modal dialog, else alive.
        assert!(t.visible(c.id, c.order), "{} closed", c.name);
        let free = t.free_point(t.rect(c.id));
        t.wheel_all(free);
        if c.modal {
            assert_eq!(t.main(), m, "{}: input behind a modal dialog", c.name);
            t.button(free, true, PointerButton::Primary);
            t.button(free, false, PointerButton::Primary);
            t.key(Key::G);
            assert_eq!(t.main(), m, "{}: input behind a modal dialog", c.name);
        } else {
            assert_ne!(t.main(), m, "{}: the timeline beside a modeless window is dead", c.name);
            t.button(free, true, PointerButton::Primary);
            t.button(free, false, PointerButton::Primary);
            let grid = t.app.cfg.show_grid;
            t.key(Key::G);
            assert_ne!(t.app.cfg.show_grid, grid, "{}: the main window takes keys again once clicked", c.name);
        }
    }
}

#[test]
fn windows_move_and_resize() {
    for c in cases() {
        let mut t = T::new(2);
        // Room for the tallest to grow.
        t.screen.y = 1300.0;
        (c.open)(&mut t);
        t.settle(6);
        let r0 = t.rect(c.id);
        let m = t.main();
        assert!((r0.center() - Pos2::ZERO - t.screen / 2.0).length() < 3.0, "{}: opens centred, got {r0:?}", c.name);
        t.settle(5);
        assert_eq!(t.rect(c.id), r0, "{}: keeps its size when left alone", c.name);

        // Title bar.
        t.drag(r0.center_top() + Vec2::new(0.0, 12.0), Vec2::new(-90.0, 30.0));
        let r1 = t.rect(c.id);
        assert!((r1.min - r0.min - Vec2::new(-90.0, 30.0)).length() < 1.5, "{}: moved from {r0:?} to {r1:?}", c.name);
        assert!((r1.size() - r0.size()).length() < 1.5, "{}: moving changed the size", c.name);

        // Edges and the corner: larger, then back.
        let edge = |r: Rect| r.right_center() - Vec2::new(0.5, 0.0);
        t.drag(edge(r1), Vec2::new(70.0, 0.0));
        let r2 = t.rect(c.id);
        assert!((r2.width() - r1.width() - 70.0).abs() < 2.0, "{}: wider {r1:?} → {r2:?}", c.name);
        t.drag(r2.center_bottom() - Vec2::new(0.0, 0.5), Vec2::new(0.0, 60.0));
        let r3 = t.rect(c.id);
        assert!((r3.height() - r2.height() - 60.0).abs() < 2.0, "{}: taller {r2:?} → {r3:?}", c.name);
        t.drag(r3.right_bottom() - Vec2::splat(1.0), Vec2::new(-60.0, -50.0));
        let r4 = t.rect(c.id);
        assert!(r4.width() < r3.width() - 40.0 && r4.height() < r3.height() - 30.0, "{}: smaller {r3:?} → {r4:?}", c.name);
        t.settle(5);
        assert_eq!(t.rect(c.id), r4, "{}: keeps the size it was given", c.name);
        assert!((r4.min - r1.min).length() < 1.5, "{}: resizing moved it", c.name);
        assert_eq!(t.main(), m, "{}: dragging the window changed the timeline", c.name);
    }
}

/// A closed window opens again where the user left it, at the size it was
/// given, also after the app was started again.
#[test]
fn reopened_window_keeps_its_place_and_size() {
    for c in cases().into_iter().chain(boxes()) {
        let mut t = T::new(2);
        t.open(&c);
        let r0 = t.rect(c.id);
        t.close(&c);

        // Not touched: opens as before.
        t.open(&c);
        assert_eq!(t.rect(c.id), r0, "{}: opens the same way when left alone", c.name);
        t.click(r0.center_top() + Vec2::new(0.0, 12.0));
        t.close(&c);
        assert_eq!(t.places(), vec![], "{}: a click is not a move", c.name);

        // Moved: the same size, there.
        t.open(&c);
        t.drag(r0.center_top() + Vec2::new(0.0, 12.0), Vec2::new(-90.0, 40.0));
        let r1 = t.rect(c.id);
        assert!((r1.min - r0.min).length() > 90.0, "{}: did not move", c.name);
        t.close(&c);
        t.open(&c);
        assert_eq!(t.rect(c.id), r1, "{}: opens where it was moved to", c.name);

        // Resized by the corner, then by the left edge (which moves it too).
        t.drag(r1.right_bottom() - Vec2::splat(1.0), Vec2::new(60.0, 50.0));
        t.drag(t.rect(c.id).left_center() + Vec2::new(0.5, 0.0), Vec2::new(-30.0, 0.0));
        let r2 = t.rect(c.id);
        let grown = r2.size() - r1.size() - Vec2::new(90.0, if c.fixed_height { 0.0 } else { 50.0 });
        assert!(grown.length() < 3.0 && r2.left() < r1.left() - 25.0, "{}: {r1:?} → {r2:?}", c.name);
        for _ in 0..3 {
            t.close(&c);
            t.open(&c);
            assert_eq!(t.rect(c.id), r2, "{}: opens at the size it was given", c.name);
        }
        t.close(&c);

        // The next run reads it from the settings.
        let saved = t.places();
        assert_eq!(saved.len(), 1, "{}: {saved:?}", c.name);
        let mut u = T::new(2);
        crate::win::load_places(&u.ctx, saved.iter().map(|(k, v)| (k, v)));
        u.open(&c);
        let r3 = u.rect(c.id);
        assert!((r3.min - r2.min).length() < 0.6 && (r3.size() - r2.size()).length() < 0.6, "{}: {r2:?} → {r3:?} after a restart", c.name);
        u.close(&c);

        // A smaller main window still shows all of it; the place is kept.
        u.screen = Vec2::new(1100.0, 800.0);
        u.settle(3);
        u.open(&c);
        let r4 = u.rect(c.id);
        assert!(Rect::from_min_size(Pos2::ZERO, u.screen).expand(0.5).contains_rect(r4), "{}: {r4:?} is outside", c.name);
        u.close(&c);
        u.screen = SCREEN;
        u.settle(3);
        u.open(&c);
        assert_eq!(u.rect(c.id), r3, "{}: back in a large window", c.name);
    }
}

/// A message that was only moved is still as large as its text.
#[test]
fn a_moved_message_fits_its_text() {
    let id = Id::unique(("info_dialog", "T"));
    let mut t = T::new(1);
    let show = |t: &mut T, lines: usize| {
        t.app.show_info("T", "line\n".repeat(lines));
        t.settle(6);
        t.rect(id)
    };
    let r0 = show(&mut t, 2);
    t.drag(r0.center_top() + Vec2::new(0.0, 12.0), Vec2::new(-200.0, 100.0));
    let r1 = t.rect(id);
    t.key(Key::Escape);
    t.settle(3);
    let r2 = show(&mut t, 12);
    assert_eq!(r2.min, r1.min);
    assert!(r2.height() > r1.height() + 80.0, "{r1:?} → {r2:?}");
}

/// An edge dragged out and back again in one go leaves the size alone.
#[test]
fn an_edge_dragged_back_keeps_the_size() {
    let id = Id::unique("settings_dialog");
    let mut t = T::new(1);
    t.app.open_settings();
    t.settle(6);
    let r0 = t.rect(id);
    let q = r0.right_center() - Vec2::new(0.5, 0.0);
    t.button(q, true, PointerButton::Primary);
    for dx in [40.0, 90.0, 0.0] {
        t.run(vec![Event::PointerMoved(q + Vec2::new(dx, 0.0))]);
    }
    t.button(q, false, PointerButton::Primary);
    t.settle(3);
    assert_eq!(t.rect(id), r0);
    t.key(Key::Escape);
    t.settle(3);
    t.app.open_settings();
    t.settle(6);
    assert_eq!(t.rect(id), r0);
}

/// Hand-edited or damaged settings never break a window.
#[test]
fn bad_saved_places_are_ignored() {
    let id = Id::unique("settings_dialog");
    let mut t = T::new(1);
    t.app.open_settings();
    t.settle(6);
    let r0 = t.rect(id);
    for (bad, usual) in [("", true), ("abc", true), ("1,2,3", true), ("nan,5", true), ("10,20,-5,900", true), ("-9000,-9000", false), ("99999,99999,99999,99999", false), ("0,0,1,1", false)] {
        let mut t = T::new(1);
        crate::win::load_places(&t.ctx, [(&"settings".to_string(), &bad.to_string())]);
        t.app.open_settings();
        t.settle(6);
        let r = t.rect(id);
        assert_eq!(r == r0, usual, "{bad}: {r:?}");
        assert!(Rect::from_min_size(Pos2::ZERO, SCREEN).expand(0.5).contains_rect(r) && r.width() >= 640.0 && r.height() >= 400.0, "{bad}: {r:?}");
    }
}

/// The wheel over the timeline's own context menu stays there too.
#[test]
fn menus_cover_the_timeline() {
    let mut t = T::new(1);
    let q = t.free_point(Rect::NOTHING) + Vec2::new(100.0, 100.0);
    t.button(q, true, PointerButton::Secondary);
    t.button(q, false, PointerButton::Secondary);
    t.settle(3);
    assert!(egui::Popup::is_any_open(&t.ctx));
    let m = t.main();
    t.wheel_all(q + Vec2::new(20.0, 20.0));
    assert_eq!(t.main(), m);
}

/// A pan that began on the timeline goes on when the pointer leaves it.
#[test]
fn a_timeline_drag_survives_crossing_a_window() {
    let mut t = T::new(1);
    t.app.open_investigation_notebook();
    t.settle(6);
    let id = Id::unique("investigation_notebook_dialog");
    let win = t.rect(id);
    let q = t.free_point(win);
    let d = t.app.doc_mut().unwrap();
    d.zoom_center(5.0);
    t.settle(2);
    let t0 = t.app.doc().unwrap().t0;
    t.button(q, true, PointerButton::Primary);
    t.run(vec![Event::PointerMoved(q + Vec2::new(40.0, 0.0))]);
    t.run(vec![Event::PointerMoved(win.center())]);
    t.run(vec![]);
    let d = t.app.doc().unwrap();
    let want = t0 - (win.center().x - q.x) as f64 * d.tpp;
    assert!((d.t0 - want).abs() < d.tpp * 2.0, "{} != {want}", d.t0);
    t.button(win.center(), false, PointerButton::Primary);
    assert_eq!(t.rect(id), win);
}

/// The small boxes of the Notebook and the AI panel: modal over their
/// window, movable, resizable, closed by Esc.
#[test]
fn nested_boxes_move_and_close() {
    type Open = fn(&mut T);
    let boxes: [(&str, Id, Open); 4] = [
        ("Context details", Id::unique("nb_modal").with("context"), |t| {
            t.app.open_investigation_notebook();
            t.settle(3);
            t.app.nb.dlg.as_mut().unwrap().test_open_context("line\n".repeat(200));
        }),
        ("Confirm", Id::unique("nb_modal").with(("confirm", "New investigation")), |t| {
            t.app.open_investigation_notebook();
            t.settle(3);
            t.app.nb.dlg.as_mut().unwrap().test_open_confirm_new();
        }),
        ("AI language", Id::unique("ai_lang_dialog"), |t| {
            t.app.show_ai = true;
            t.app.right_tab = RightTab::Ai;
            t.settle(2);
            t.app.ai.test_open_boxes(true);
        }),
        ("AI context", Id::unique("ai_ctx_box"), |t| {
            t.app.show_ai = true;
            t.app.right_tab = RightTab::Ai;
            t.settle(2);
            t.app.ai.test_open_boxes(false);
        }),
    ];
    for (name, id, open) in boxes {
        let mut t = T::new(1);
        open(&mut t);
        t.settle(6);
        assert!(t.visible(id, egui::Order::Middle), "{name} did not open");
        let r0 = t.rect(id);
        let m = t.main();
        t.wheel_all(r0.center());
        t.wheel_all(Pos2::new(300.0, 500.0));
        t.drag(r0.center_top() + Vec2::new(0.0, 12.0), Vec2::new(-80.0, 60.0));
        let r1 = t.rect(id);
        assert!((r1.min - r0.min - Vec2::new(-80.0, 60.0)).length() < 1.5, "{name}: moved from {r0:?} to {r1:?}");
        t.drag(r1.right_bottom() - Vec2::splat(1.0), Vec2::new(50.0, 40.0));
        let r2 = t.rect(id);
        assert!((r2.size() - r1.size() - Vec2::new(50.0, 40.0)).length() < 3.0, "{name}: resized {r1:?} → {r2:?}");
        assert_eq!(t.main(), m, "{name}: the timeline took input");
        t.key(Key::Escape);
        t.settle(3);
        assert!(!t.visible(id, egui::Order::Middle), "{name}: Esc closes it");
    }
}

/// The bug: Esc left the Notebook, the Corridor Inspector and the plots open.
#[test]
fn esc_closes_every_window() {
    for c in cases().into_iter().chain(boxes()) {
        let mut t = T::new(2);
        t.open(&c);
        t.key(Key::Escape);
        t.settle(3);
        assert!(!t.visible(c.id, c.order), "{}: still open", c.name);
    }
}

/// One Esc closes one window, the front one first, and then the main window
/// has the keys again.
#[test]
fn esc_closes_one_window_at_a_time() {
    let (nb, ci) = (Id::unique("investigation_notebook_dialog"), Id::unique("corridor_inspector"));
    let open = |t: &T| (t.visible(nb, egui::Order::Middle), t.visible(ci, egui::Order::Middle));
    let mut t = T::new(2);
    t.app.toggle_focus();
    assert!(t.app.focus_mode);
    t.app.open_investigation_notebook();
    t.settle(6);
    t.app.open_inspector("heatmap");
    t.settle(6);
    assert_eq!(open(&t), (true, true));
    t.key(Key::Escape);
    t.settle(3);
    assert_eq!(open(&t), (true, false));
    assert!(t.app.focus_mode, "the key was for the window");
    t.key(Key::Escape);
    t.settle(3);
    assert_eq!(open(&t), (false, false));
    assert!(t.app.focus_mode);
    t.key(Key::Escape);
    assert!(!t.app.focus_mode);
}

/// An open list or menu takes Esc first; a text field does not.
#[test]
fn esc_closes_a_menu_before_its_window() {
    let menus = [("Corridor Inspector", "All paths"), ("Notebook", "⋯"), ("Settings", "Dark"), ("Analysis Findings", "All")];
    for (name, text) in menus {
        let c = cases().into_iter().find(|c| c.name == name).unwrap();
        let mut t = T::new(1);
        t.open(&c);
        t.click_text(text);
        assert!(egui::Popup::is_any_open(&t.ctx), "{name}: no menu at {text:?}");
        t.key(Key::Escape);
        t.settle(3);
        assert!(!egui::Popup::is_any_open(&t.ctx), "{name}: Esc closes the menu");
        assert!(t.visible(c.id, c.order), "{name}: and leaves the window");
        t.key(Key::Escape);
        t.settle(3);
        assert!(!t.visible(c.id, c.order), "{name}: still open");
    }
    // The question is 60 px below its heading.
    for (name, at, down) in [("Notebook", "What do you want to understand?", 60.0), ("Corridor Inspector", "Filter paths by task na…", 0.0)] {
        let c = cases().into_iter().find(|c| c.name == name).unwrap();
        let mut t = T::new(1);
        t.open(&c);
        if name == "Notebook" {
            t.click_text("Edit question");
        }
        let at = t.text(at).expect(name) + Vec2::new(0.0, down);
        t.click(at);
        assert!(t.ctx.egui_wants_keyboard_input(), "{name}: no text field at {at:?}");
        t.key(Key::Escape);
        t.settle(3);
        assert!(!t.visible(c.id, c.order), "{name}: still open from its text field");
    }
}

/// Dialogs sized to their content open with all of it in view, and no taller.
#[test]
fn dialogs_open_at_the_size_of_their_content() {
    for (name, id, open, lo, hi) in [
        ("About", Id::unique("about_dialog"), Dialog::About, 702.0, 740.0),
        ("Shortcuts", Id::unique("shortcuts_dialog"), Dialog::Shortcuts, 1000.0, 1050.0),
        ("Jump", Id::unique("jump_dialog"), Dialog::JumpToTime(String::new()), 90.0, 130.0),
        ("Info", Id::unique(("info_dialog", "T")), Dialog::Info("T".into(), "a\nb\n\nc".into()), 130.0, 180.0),
        ("Wrapped info", Id::unique(("info_dialog", "T")), Dialog::Info("T".into(), "a long line of words ".repeat(40)), 180.0, 260.0),
        ("Long info", Id::unique(("info_dialog", "T")), Dialog::Info("T".into(), "line\n".repeat(300)), 800.0, 910.0),
    ] {
        let mut t = T::new(1);
        t.app.dialog = open;
        t.settle(6);
        let h = t.rect(id).height();
        assert!(h > lo && h < hi, "{name} opens {h} points tall");
    }
}

// ---------------------------------------------------------------- guided demo

const DEMO_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../BTFViewer/demos/demo_8cores");
const DEMO_PACKAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../BTFViewer/builds/demo_8cores.btfw");

/// Plays nothing; a clip is over at once.
struct Silent;

impl btf_core::demo::audio::Audio for Silent {
    fn start(&mut self, path: &std::path::Path) -> Result<(), String> {
        if path.is_file() { Ok(()) } else { Err(format!("no such clip: {}", path.display())) }
    }
    fn stop(&mut self) {}
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn finished(&mut self) -> bool {
        true
    }
}

impl T {
    fn with_demo(n: usize, time_scale: f64) -> T {
        let mut t = T::new(n);
        t.app.demo.time_scale = time_scale;
        t.app.demo.audio = || Box::new(Silent);
        t
    }

    /// Frames until `done`, which also sees each one.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut T) -> bool) {
        for _ in 0..20_000 {
            if done(self) {
                return;
            }
            self.run(vec![]);
            std::thread::sleep(Duration::from_micros(300));
        }
        panic!("{what}: {:?} {:?}", self.app.status_text(), self.app.dialog_text());
    }

    fn start_demo(&mut self, path: &str) {
        self.app.open_file(path.into());
        self.until("the demo did not start", |t| t.app.demo.running());
    }

    /// One action, as the player and the localhost API send them.
    fn op(&mut self, p: serde_json::Value) -> Result<serde_json::Value, String> {
        let rx = self.app.demo.ask_window(p);
        for _ in 0..2000 {
            self.run(vec![]);
            match rx.try_recv() {
                Ok(a) => return a,
                Err(std::sync::mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_micros(300)),
                Err(e) => panic!("{e}"),
            }
        }
        panic!("no answer");
    }
}

#[test]
fn the_bundled_demo_plays_to_the_end() {
    use std::collections::BTreeSet;
    let mut t = T::with_demo(1, 0.0);
    t.start_demo(DEMO_DIR);
    let (mut steps, mut windows, mut tabs, mut captions) = (vec![], BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut most_cursors = 0;
    t.until("the demo did not end", |t| {
        let Some(s) = t.app.demo.status() else { return true };
        if steps.last() != Some(&s) {
            steps.push(s);
        }
        let a = &t.app;
        let open = [("settings", a.settings_ui.is_some()), ("notebook", a.nb.dlg.is_some()), ("inspector", a.inspector.open), ("plot", a.plot.open), ("core view", a.doc().unwrap().core_view), ("highlight", a.doc().unwrap().locked_task.is_some()), ("find", !a.doc().unwrap().find_query.is_empty())];
        windows.extend(open.iter().filter(|o| o.1).map(|o| o.0));
        tabs.insert(a.right_tab as u8);
        captions.extend(a.demo.caption_text().map(String::from));
        most_cursors = most_cursors.max(a.doc().unwrap().cursors.len());
        false
    });
    assert_eq!(t.app.status_text(), Some("Demo finished"), "{steps:?}");
    assert_eq!(t.app.dialog_text(), None);
    for n in 1..=24 {
        assert!(steps.iter().any(|s| s.contains(&format!("{n}/24"))), "step {n}: {steps:?}");
    }
    assert_eq!(windows.into_iter().collect::<Vec<_>>(), ["core view", "find", "highlight", "inspector", "notebook", "plot", "settings"]);
    assert_eq!(tabs.len(), 5);
    assert!(captions.contains("Welcome to BTFViewer Demo") && captions.contains("Open File"), "{captions:?}");
    assert!(most_cursors >= 2);
    // Nothing of the demo is left, and the windows it opened are closed.
    assert!(!t.app.demo.visible() && t.app.settings_ui.is_none() && !t.app.inspector.open && !t.app.plot.open);
}

#[test]
fn demo_actions_change_the_window() {
    use serde_json::json;
    let mut t = T::with_demo(1, 0.0);
    let (lo, hi) = t.app.doc().map(|d| (d.trace.time_min, d.trace.time_max)).unwrap();
    let us = |n: i64| lo + n;
    // Highlight: the row comes into view, the view mode stays.
    let task = t.app.doc().unwrap().trace.tasks.last().unwrap().clone();
    t.op(json!({"op": "highlight", "task": task})).unwrap();
    t.settle(2);
    let d = t.app.doc().unwrap();
    assert!(d.locked_task.as_ref() == Some(&task) && !d.core_view);
    t.op(json!({"op": "highlight", "task": "Core_1"})).unwrap();
    let d = t.app.doc().unwrap();
    assert!(d.core_view && d.locked_task.is_none() && d.expanded_cores.contains("Core_1"));
    assert_eq!(t.op(json!({"op": "view_mode", "mode": "task"})).unwrap(), json!({"view_mode": "task", "scene": "task"}));

    // Cursors, with a zoom to them.
    let r = t.op(json!({"op": "cursors", "times": format!("{},{}", us(1000), us(5000)), "limit": "true", "zoom": "1"})).unwrap();
    assert_eq!(r, json!({"cursors": [us(1000), us(5000)]}));
    let (a, b) = t.app.doc().unwrap().visible_range();
    assert!((a - us(800) as f64).abs() < 2.0 && (b - us(5200) as f64).abs() < 2.0, "{a} {b}");
    assert!(t.app.limit_to_cursors && t.op(json!({"op": "limit", "on": "false"})).unwrap() == json!({"limit": false}));
    assert!(t.op(json!({"op": "target", "name": "toolbar_limit"})).unwrap_err().contains("missing"));
    t.op(json!({"op": "clear_cursors"})).unwrap();
    assert!(t.app.doc().unwrap().cursors.is_empty());

    // The view.
    t.op(json!({"op": "zoom_view"})).unwrap();
    assert!(t.app.doc().unwrap().at_fit());
    assert_eq!(t.op(json!({"op": "zoom_range", "start": us(9000), "end": us(2000)})).unwrap(), json!({"start": us(2000), "end": us(9000)}));
    t.until("zoom", |t| t.app.doc().is_some_and(|d| !d.at_fit()));
    assert_eq!(t.op(json!({"op": "move_view", "time": "0"})).unwrap(), json!({"time": null, "align_left": true, "task": ""}));
    assert_eq!(t.app.doc().unwrap().t0, lo as f64);
    let r = t.op(json!({"op": "jump_wcet", "task": task})).unwrap();
    assert_eq!(r["found"], true);
    let seg = t.app.doc().unwrap().locked_segment.clone().unwrap();
    assert!(json!(seg.start) == r["start"] && seg.mk == task && seg.end <= hi);

    // Statistics: one section open, near the top of the panel.
    t.app.stats.pins = vec!["cores".into()];
    t.op(json!({"op": "stats_section", "id": "tasks"})).unwrap();
    t.settle(5);
    assert!(t.app.stats.pins.is_empty() && !t.app.stats.is_collapsed("tasks") && t.app.stats.is_collapsed("cores"));
    t.op(json!({"op": "set_text", "target": "stats_find", "text": "triage"})).unwrap();
    assert_eq!(t.app.stats.find, "triage");
    t.op(json!({"op": "press_enter", "target": "stats_find"})).unwrap();
    assert!(t.app.stats.find.is_empty() && ["anomalies", "worst", "patterns"].iter().all(|s| !t.app.stats.is_collapsed(s)));
    let found = |q: &str| crate::stats_panel::find_sections(q).into_iter().map(|h| h.0).collect::<Vec<_>>();
    assert_eq!(found("Sync"), ["cat:SYNC", "sync", "sync_level"]);
    assert_eq!(found("lock"), ["block", "mutex_block"]);

    // Panels, windows, find.
    for (n, tab) in [("marks", RightTab::Marks), ("find", RightTab::Find), ("legend", RightTab::Legend), ("ai", RightTab::Ai), ("stats", RightTab::Stats)] {
        assert_eq!(t.op(json!({"op": "panel", "name": n})).unwrap(), json!({"panel": n}));
        assert!(t.app.right_tab == tab);
    }
    assert_eq!(t.op(json!({"op": "find", "query": "Runner"})).unwrap(), json!({"query": "Runner", "cleared": false, "next": true}));
    assert!(t.app.doc().unwrap().find_pos.is_some());
    assert_eq!(t.op(json!({"op": "settings", "page": "ai settings"})).unwrap(), json!({"settings": "AI"}));
    assert!(t.app.settings_ui.is_some());
    assert_eq!(t.op(json!({"op": "ui", "action": "settings", "close": "true"})).unwrap(), json!({"settings": "closing"}));
    t.settle(2);
    assert!(t.app.settings_ui.is_none() && t.app.dialog == Dialog::None);
    assert_eq!(t.op(json!({"op": "chord"})).unwrap(), json!({"heatmap": "opening", "mode": "chord"}));
    assert_eq!(t.op(json!({"op": "heatmap", "action": "close"})).unwrap(), json!({"heatmap": "closed", "found": true}));
    t.op(json!({"op": "tick_dist"})).unwrap();
    assert!(t.app.plot.open);
    t.op(json!({"op": "tick_dist", "close": 1})).unwrap();
    assert!(!t.app.plot.open);
    assert_eq!(t.op(json!({"op": "notebook", "scaffold": true})).unwrap(), json!({"notebook": "open", "scaffolded": true}));
    t.settle(3);
    let marks = t.app.doc().unwrap().investigation.as_ref().unwrap()["bookmarks"].as_array().unwrap().len();
    assert!(marks > 0, "the findings are in the notebook");
    assert_eq!(t.op(json!({"op": "notebook", "open": "no"})).unwrap(), json!({"notebook": "closed", "found": true}));

    // Mistakes in a script are told apart.
    for (p, e) in [
        (json!({"op": "nope"}), "unknown demo op 'nope'"),
        (json!({"op": "ui"}), "ui/command requires action="),
        (json!({"op": "panel", "name": "x"}), "unknown panel 'x'"),
        (json!({"op": "view_mode", "mode": "x"}), "view_mode must be task or core, got 'x'"),
        (json!({"op": "target", "name": "x"}), "unknown target 'x'"),
        (json!({"op": "cursors"}), "cursors requires times="),
        (json!({"op": "cursors", "times": "1 parsec"}), "bad time '1 parsec'"),
        (json!({"op": "zoom_range", "times": [1]}), "zoom_range needs start/end or two times"),
        (json!({"op": "zoom_range", "start": 1, "end": 2, "unit": "h"}), "unknown time unit 'h'"),
        (json!({"op": "jump_wcet"}), "jump_wcet requires task="),
        (json!({"op": "jump_wcet", "task": "nobody"}), "unknown task 'nobody'"),
    ] {
        assert_eq!(t.op(p.clone()).unwrap_err(), e, "{p}");
    }
}

/// Every widget a script can name can be pointed at.
#[test]
fn demo_targets_are_where_the_widgets_are() {
    let mut t = T::with_demo(1, 0.0);
    let (a, b) = t.app.doc().map(|d| (d.trace.time_min + 1000, d.trace.time_min + 9000)).unwrap();
    t.app.doc_mut().unwrap().cursors = vec![a, b];
    t.app.limit_to_cursors = true;
    t.app.stats.scroll_to_section("health");
    t.settle(6);
    let mut seen = vec![];
    for name in [
        "toolbar_open", "toolbar_horiz", "toolbar_vert", "toolbar_1to1", "toolbar_fit", "toolbar_task", "toolbar_core", "toolbar_load", "toolbar_limit",
        "rail_heatmap", "rail_analysis", "rail_notebook", "rail_compare", "rail_snapshot", "rail_help", "rail_settings",
        "stats_tab", "marks_tab", "find_tab", "legend_tab", "ai_tab",
        "stats_summary", "stats_export_html", "stats_health", "stats_tick_dist", "stats_find",
    ] {
        let r = t.op(serde_json::json!({"op": "target", "name": name})).unwrap_or_else(|e| panic!("{name}: {e}"));
        let at = (r["x"].as_i64().unwrap(), r["y"].as_i64().unwrap());
        assert!(!seen.contains(&at), "{name} is at {at:?} like another one");
        seen.push(at);
    }
}

#[test]
fn a_running_demo_takes_esc_and_space() {
    let mut t = T::with_demo(1, 0.2);
    t.start_demo(DEMO_PACKAGE);
    let trace = t.app.doc().unwrap().path.clone();
    assert!(crate::export_host::is_staged(&trace), "{trace}");
    let steps = |t: &T| t.app.demo.status().unwrap();
    t.until("the first step", |t| steps(t).contains("1/24"));
    t.until("the buttons", |t| t.app.demo.armed());
    let grid = t.app.cfg.show_grid;
    t.key(Key::Space);
    assert!(t.app.demo.paused());
    t.key(Key::G);
    assert!(t.app.cfg.show_grid != grid, "other keys go to the window");
    t.key(Key::Space);
    assert!(!t.app.demo.paused());

    // The next section, by its button.
    let bar = t.app.demo.bar();
    t.click(bar.left_center() + Vec2::new(73.0, 0.0));
    t.until("the next step", |t| steps(t).contains("2/24"));
    // The pointer of the demo goes away when the mouse moves.
    t.until("the demo pointer", |t| t.app.demo.pointer_at().is_some());
    t.run(vec![Event::PointerMoved(Pos2::new(700.0, 500.0))]);
    assert_eq!(t.app.demo.pointer_at(), None);

    t.key(Key::Escape);
    assert!(t.app.demo.running());
    assert_eq!(t.app.status_text(), Some("Esc: press again to stop the demo"));
    t.key(Key::Escape);
    assert!(!t.app.demo.visible());
    assert_eq!(t.app.status_text(), Some("Demo stopped"));
    t.settle(5);
    assert!(!t.app.demo.visible());
    // Again, from the trace that is open already; opening something else ends it.
    t.app.open_file(DEMO_DIR.to_string() + "/demo/script.xml");
    t.until("the second start", |t| t.app.demo.running());
    t.app.open_file(DEMO_DIR.to_string());
    assert!(t.app.demo.running() && t.app.tabs.len() == 3);
    let other = t.app.tabs[0].doc.path.clone();
    t.app.open_file(other);
    assert!(!t.app.demo.visible() && t.app.active == 0);
}

#[test]
fn files_that_are_no_demo_say_so() {
    let mut t = T::with_demo(1, 0.0);
    let dir = std::env::temp_dir().join(format!("btf-no-demo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let xml = dir.join("x.xml");
    std::fs::write(&xml, "<a/>").unwrap();
    t.app.open_file(xml.to_string_lossy().into_owned());
    assert_eq!(t.app.dialog_text(), Some(("Open Error", "Not a demo pack XML, or no BTF trace was found next to it.")));
    let _ = std::fs::remove_file(&xml);
    let _ = std::fs::remove_dir(&dir);
}

/// Tab and Shift+Tab walk the segments of the other tasks.
#[test]
fn tab_walks_the_segments() {
    let mut t = T::new(1);
    let tab = |t: &mut T, shift: bool| {
        let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
        t.run(vec![Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers }]);
        t.settle(1);
        t.app.doc().unwrap().locked_segment.clone().expect("a segment")
    };
    let c = t.app.doc().unwrap().visible_range().0 as i64 + 500;
    t.app.doc_mut().unwrap().cursors = vec![c];
    let view = t.app.doc().unwrap().t0;
    let first = tab(&mut t, true);
    assert!(first.start >= c && t.app.doc().unwrap().t0 == view, "from the cursor on, without moving the view");
    let second = tab(&mut t, false);
    assert!(second.start >= first.start && second.mk != first.mk);
    let third = tab(&mut t, false);
    assert!(third.start >= second.start && third.mk != second.mk);
    let back = tab(&mut t, true);
    assert!(back.start <= third.start && back.mk != third.mk);
    let (a, b) = t.app.doc().unwrap().visible_range();
    assert!(a <= back.start as f64 && back.start as f64 <= b);

    // In core view on one core only.
    t.app.set_view_mode(true);
    let mut last = tab(&mut t, false);
    for _ in 0..5 {
        let s = tab(&mut t, false);
        assert!(s.core == last.core && s.mk != last.mk);
        last = s;
    }
    // Not behind a dialog, and a text field keeps it.
    t.app.dialog = Dialog::About;
    t.settle(3);
    assert_eq!(tab(&mut t, false), last);
}

#[test]
fn the_right_panel_keeps_its_width() {
    let mut t = T::new(1);
    t.settle(3);
    let w = t.app.right_w;
    assert_eq!(w, crate::app::RIGHT_DOCK_DEFAULT_W, "the icon rail is part of the width");
    use crate::app::RightTab as R;
    for tab in [R::Marks, R::Find, R::Legend, R::Ai, R::Stats] {
        t.app.right_tab = tab;
        t.settle(3);
        assert_eq!(t.app.right_w, w);
    }
}

impl T {
    /// The part of the Analysis Findings window called `name`.
    fn an(&self, name: &str) -> Rect {
        crate::analysis_dialog::marked(&self.ctx, name)
    }

    fn press(&mut self, name: &str) {
        let r = self.an(name);
        assert!(r.is_positive(), "{name} is not on screen");
        self.click(r.center());
    }

    fn selected(&self) -> String {
        self.app.analysis_selected()
    }
}

/// The Analysis Findings window open on the first of two traces.
fn analysis() -> T {
    let mut t = T::new(2);
    t.app.open_analysis();
    t.settle(6);
    assert!(!t.selected().is_empty(), "the first finding is selected");
    t
}

#[test]
fn findings_are_triaged() {
    use btf_core::analysis::Queue;
    let mut t = analysis();
    let first = t.selected();
    let ids: Vec<String> = t.app.analysis.dlg.as_ref().unwrap().data.findings.iter().map(|f| f["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(crate::ai_panel::ai_context(&t.app).selected_finding, first);

    // Another row, by mouse and by key.
    let other = ids.iter().find(|i| **i != first && t.an(i).is_positive()).unwrap().clone();
    t.press(&other);
    assert_eq!(t.selected(), other);
    t.key(Key::Home);
    t.key(Key::ArrowDown);
    t.key(Key::ArrowDown);
    assert!(!t.selected().is_empty());
    t.press(&other);

    // Done and back; then dismissed, with a reason.
    t.press("Done");
    assert_eq!(t.app.analysis.triage.queue(&other), Queue::Done);
    assert_ne!(t.selected(), other, "it left the queue");
    t.press("queue:Done");
    assert_eq!(t.selected(), other);
    t.press("Undo");
    assert_eq!(t.app.analysis.triage.queue(&other), Queue::Open);
    t.press("queue:Open");
    let id = t.selected();
    let done = |t: &T| t.app.analysis.triage.is_done(&id);
    t.press("Add to investigation");
    assert!(t.app.nb.dlg.as_ref().is_some_and(|d| d.open), "the notebook opens");
    let marks = t.app.doc().unwrap().investigation.as_ref().unwrap()["bookmarks"].as_array().unwrap().len();
    assert_eq!(marks, 1);
    t.app.nb.dlg = None;
    t.settle(3);
    assert!(!done(&t));

    t.press("Dismiss…");
    let prompt = Id::unique(("nb_qinput", "Dismiss finding"));
    assert!(t.visible(prompt, egui::Order::Foreground));
    t.run(vec![Event::Text("known".into())]);
    t.key(Key::Enter);
    t.settle(3);
    assert_eq!(t.app.analysis.triage.dismissed.get(&id).map(String::as_str), Some("known"));
    assert_ne!(t.selected(), id, "it left the queue");
    t.press("queue:Dismissed");
    assert_eq!(t.selected(), id);
    t.press("Restore");
    assert!(t.selected().is_empty(), "the queue is empty again");

    // Closed and opened again: the triage is kept, on this tab only.
    t.app.analysis.triage.done(&id);
    t.key(Key::Escape);
    assert!(t.app.analysis.dlg.is_none(), "Esc closes it");
    t.app.open_analysis();
    t.settle(4);
    assert!(done(&t));
    t.app.active = 1;
    t.settle(3);
    assert!(t.app.analysis.dlg.is_none() && !done(&t), "another trace starts afresh");
}

/// "Show on timeline" goes to the slice or gap a finding quotes, not to the
/// time its duration looks like, and says when there is no such moment.
#[test]
fn findings_show_the_slice_they_quote() {
    let mut t = analysis();
    let trace = t.app.doc().unwrap().trace.clone();
    let events = btf_core::stats::ux::harvest(&trace, None, None);
    let ids = t.app.analysis.dlg.as_ref().unwrap().shown();
    let mut seen = vec![];
    // The arrow key also stops at the groups' headers.
    for _ in 0..2 * ids.len() {
        let (id, before) = (t.selected(), t.app.doc().unwrap().cursors.clone());
        t.press("Show on timeline");
        let at = t.app.doc().unwrap().cursors.iter().copied().find(|c| !before.contains(c));
        let said = t.app.status_text().unwrap_or_default().to_string();
        match id.as_str() {
            "exec_max" | "blocking" => {
                let kind = if id == "exec_max" { "exec" } else { "block" };
                let e = events.iter().find(|e| e.kind == kind && Some(e.jump_ns) == at).expect("on a slice or gap");
                let longest = events.iter().filter(|o| o.kind == kind && o.mk == e.mk).map(|o| o.duration).max();
                assert_eq!(Some(e.duration), longest, "{id}");
                assert!(said.contains(&format!("of {} @ ", e.task)) && !said.contains(&format!("{} ns", e.jump_ns)), "{said}");
                seen.push(id);
            }
            "load_balance_ok" | "tick_health" | "sync_bounce" => {
                assert!(at.is_none() && said.starts_with("No locatable"), "{id}: {said}");
                seen.push(id);
            }
            _ => {}
        }
        t.app.doc_mut().unwrap().cursors.clear();
        t.key(Key::ArrowDown);
        t.settle(2);
    }
    assert!(seen.iter().any(|i| i == "exec_max") && seen.iter().any(|i| i == "blocking") && seen.len() > 2, "{seen:?} of {ids:?}");
}

#[test]
fn findings_lead_to_the_timeline() {
    let mut t = analysis();
    let d = t.app.doc().unwrap();
    let before = d.cursors.len();
    t.press("Show on timeline");
    assert_eq!(t.app.doc().unwrap().cursors.len(), before + 1, "a cursor marks the evidence");
    assert!(!t.app.limit_to_cursors);

    t.press("Apply cursors");
    let d = t.app.doc().unwrap();
    assert!(d.cursors.len() == 2 && t.app.limit_to_cursors);
    let (a, b) = d.visible_range();
    assert!(d.cursors.iter().all(|c| (a..=b).contains(&(*c as f64))));
    let title = |t: &T| t.app.analysis.dlg.as_ref().unwrap().data.scope_title.clone();
    assert_eq!(title(&t), "", "the findings are still those of the whole trace");
    t.press("recalc");
    assert_eq!(title(&t), " (C1–C2)");
    t.press("Show on timeline");
    assert_eq!(t.app.doc().unwrap().cursors.len(), 2, "no cursor is added while they limit the analysis");

    t.app.right_tab = RightTab::Marks;
    t.settle(2);
    let at = t.an("Open Statistics");
    if btf_core::analysis::finding_section(&t.selected()).is_some() {
        t.click(at.center());
        assert!(matches!(t.app.right_tab, RightTab::Stats));
    }
}

#[test]
fn findings_are_filtered() {
    let mut t = analysis();
    let ids = |t: &T| t.app.analysis.dlg.as_ref().unwrap().shown();
    let all = ids(&t);
    // Below the last row there is nothing: the menus are above the list.
    t.press("Severity");
    t.press("Severity/Warning");
    let some = ids(&t);
    assert!(!some.is_empty() && some.len() < all.len(), "{some:?} of {all:?}");
    t.press("Severity");
    t.press("Severity/All");
    assert_eq!(ids(&t), all);
    t.press("Sort");
    t.press("Sort/Title");
    let mut sorted = ids(&t);
    sorted.sort();
    let mut same = all.clone();
    same.sort();
    assert_eq!(sorted, same);

    // A group closes and opens; without groups there are only findings.
    let group = t.app.analysis.dlg.as_ref().unwrap().groups().first().cloned();
    if let Some(g) = group {
        let n = ids(&t).len();
        t.press(&g);
        assert!(ids(&t).len() < n);
        t.press(&g);
        assert_eq!(ids(&t).len(), n);
        t.press("group");
        assert!(t.app.analysis.dlg.as_ref().unwrap().groups().is_empty());
    }

    // The divider, and what is remembered of it.
    let r = t.an("split");
    t.drag(r.center(), Vec2::new(60.0, 0.0));
    let moved = t.an("split");
    assert!((moved.left() - r.left() - 60.0).abs() < 2.0, "{r:?} → {moved:?}");
    let saved = t.app.rc.get("analysis_findings", "split_sizes");
    assert_eq!(saved.split(',').count(), 2, "{saved}");
    t.press("close");
    t.app.open_analysis();
    t.settle(4);
    assert!((t.an("split").left() - moved.left()).abs() < 2.0);
}

/// "Ask AI ▾ ▸ Explain ▸ Deep" and the other pull-downs of the window.
#[test]
fn findings_ask_the_ai() {
    let mut t = analysis();
    t.press("more");
    t.press("Save recipe…");
    assert!(t.visible(Id::unique(("nb_qinput", "Save recipe")), egui::Order::Foreground));
    t.key(Key::Enter);
    t.settle(3);
    assert!(t.app.rc.get("ai", "user_investigation_templates").contains("\"analysis_recipe\""));

    t.app.rc.set("ai", "enabled", "0");
    let id = t.selected();
    t.press("ask");
    let explain = t.an("Explain");
    t.run(vec![Event::PointerMoved(explain.center())]);
    t.settle(20);
    let deep = t.an("Deep");
    assert!(deep.left() >= explain.right(), "the submenu opens beside it: {explain:?} {deep:?}");
    t.click(deep.center());
    assert!(matches!(t.app.dialog, Dialog::Settings), "the AI is off: its settings open");
    assert_eq!(t.selected(), id);
}

/// Two cursors do not limit Statistics by themselves; the strip offers it.
#[test]
fn cursors_offer_a_scope() {
    let mut t = T::new(1);
    t.settle(2);
    assert!(!t.app.limit_to_cursors);
    let (a, b) = { let d = t.app.doc().unwrap(); (d.trace.time_min, d.trace.time_max) };
    t.app.doc_mut().unwrap().cursors = vec![a, (a + b) / 2];
    t.settle(2);
    assert!(!t.app.limit_to_cursors);
    let at = crate::demo_host::marked(&t.ctx, "strip:enable").expect("the offer is on screen");
    t.click(at);
    t.settle(2);
    assert!(t.app.limit_to_cursors && crate::demo_host::marked(&t.ctx, "strip:enable").is_none());
    t.app.doc_mut().unwrap().cursors.pop();
    t.settle(2);
    assert!(!t.app.limit_to_cursors, "one cursor is no range");
}

/// Timeline incident markers: a setting that shows at once and can be taken
/// back, one set per trace, and the range's own when Statistics is limited.
#[test]
fn incident_markers_follow_the_setting_and_the_scope() {
    const SWITCH: &str = "Timeline incident markers (findings + anomalies)";
    fn marks(t: &T) -> Vec<f64> {
        t.app.doc().unwrap().incident_marks.clone()
    }
    fn display(t: &mut T) {
        t.app.open_settings_at("Display");
        t.settle(6);
        t.click_text(SWITCH);
    }
    let mut t = T::new(2);
    assert!(marks(&t).is_empty() && t.incident_lines().is_empty(), "off by default");

    display(&mut t);
    // Statistics ▸ Timeline Anomalies and what the findings quote, not every event.
    assert!((1..30).contains(&marks(&t).len()), "shown while the settings are open: {:?}", marks(&t));
    t.click_text("Cancel");
    assert!(marks(&t).is_empty() && !t.app.cfg.incident_marks && !t.app.rc.get_bool("view", "show_incident_overlay"));
    display(&mut t);
    t.click_text("OK");
    assert!(t.app.rc.get_bool("view", "show_incident_overlay"));

    t.app.doc_mut().unwrap().fit_mode = true;
    t.settle(3);
    let all = marks(&t);
    let lines = t.incident_lines();
    assert!(!lines.is_empty() && lines.len() <= all.len(), "{} lines for {all:?}", lines.len());
    let trace = t.app.doc().unwrap().trace.clone();
    let events = btf_core::stats::ux::harvest(&trace, None, None);
    let longest = events.iter().filter(|e| e.kind == "exec").map(|e| e.duration).max();
    assert!(events.iter().any(|e| e.kind == "exec" && Some(e.duration) == longest && all.contains(&(e.jump_ns as f64))), "the longest slice");

    t.app.active = 1;
    t.settle(3);
    assert!(!marks(&t).is_empty() && marks(&t) != all, "the other trace has its own");
    t.app.active = 0;
    t.settle(3);
    assert_eq!(marks(&t), all);

    let (a, b) = { let d = t.app.doc().unwrap(); (d.trace.time_min, d.trace.time_max) };
    let at = |k: i64| a + (b - a) * k / 100;
    t.app.doc_mut().unwrap().cursors = vec![at(40), at(60)];
    t.app.limit_to_cursors = true;
    t.settle(3);
    let some = marks(&t);
    assert!(!some.is_empty() && some.iter().all(|m| (at(40) as f64..=at(60) as f64).contains(m)));
    // Not worked out again for every step of a drag.
    let free = t.free_point(Rect::NOTHING);
    t.button(free, true, PointerButton::Primary);
    t.app.doc_mut().unwrap().cursors = vec![at(70), at(90)];
    t.settle(3);
    assert_eq!(marks(&t), some);
    t.run(vec![Event::PointerButton { pos: free, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    t.settle(2);
    assert!(marks(&t) != some);
}

/// Settings ▸ Display: the panel switches show at once; Cancel takes them back.
#[test]
fn settings_switch_the_panels() {
    let mut t = T::new(1);
    t.app.open_settings_at("Display");
    t.settle(6);
    let was = (t.app.show_legend, t.app.show_cpu_load, t.app.cfg.show_grid);
    for text in ["Legend panel", "CPU load graph", "Grid lines"] {
        t.click_text(text);
    }
    assert_eq!((t.app.show_legend, t.app.show_cpu_load, t.app.cfg.show_grid), (!was.0, !was.1, !was.2));
    t.click_text("Cancel");
    assert_eq!((t.app.show_legend, t.app.show_cpu_load, t.app.cfg.show_grid), was);
}

/// Settings ▸ Display ▸ Analysis thresholds: they apply on OK, are there
/// again after a restart, and reach everything that judges the trace. The
/// numbers are the Python app's for this trace and these limits.
#[test]
fn task_deadlines_apply_on_ok() {
    const FLAGGED: &str = "308 slice deadline violation(s), 23 CPU budget violation(s) in scope. See Deadlines / CPU budget tables below.";
    let finding = |t: &T| {
        let all = crate::ai_panel::ai_context(&t.app).findings;
        all.iter().find(|f| f["id"] == "deadlines").map(|f| f["text"].as_str().unwrap().to_string())
    };
    let compared = |t: &T| {
        let csv = crate::ai_panel::compare_context(&t.app, 0, 1, "").unwrap().findings_text;
        csv.lines().find(|l| l.contains("Deadline misses")).unwrap().to_string()
    };
    fn section(t: &mut T) {
        t.app.show_stats = true;
        t.app.right_tab = RightTab::Stats;
        t.app.stats.collapsed.insert("deadline".into(), false);
        t.app.stats.scroll_to_section("deadline");
        t.settle(6);
    }
    /// Opens the settings from Statistics and types over what is there.
    fn edit(t: &mut T, budget: &str, lines: &[&str]) {
        section(t);
        let link = t.part("Settings → Display").expect("the link");
        t.click(link);
        t.settle(6);
        let label = t.text("CPU budget (0 = off):").expect("Settings ▸ Display");
        t.click(label + Vec2::new(120.0, 0.0));
        t.command(Key::A);
        t.run(vec![Event::Text(budget.into())]);
        let label = t.text("Task deadlines (ns):").unwrap();
        t.click(label + Vec2::new(100.0, 70.0));
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                t.key(Key::Enter);
            }
            t.run(vec![Event::Text(line.to_string())]);
        }
        t.settle(2);
    }
    let mut t = T::new(2);
    assert_eq!((finding(&t), t.app.thresholds.clone()), (None, Default::default()));
    let before = compared(&t);
    section(&mut t);
    assert!(t.text("Configure deadline / CPU budget thresholds in Settings → Display (Analysis thresholds)").is_some() && t.text("Slice over deadline").is_none());

    edit(&mut t, "5", &["CS[7]=100000", "Runner=50000"]);
    assert_eq!(finding(&t), None, "not before OK");
    t.click_text("Cancel");
    assert_eq!((finding(&t), t.app.rc.get("analysis", "task_deadlines")), (None, String::new()));

    t.app.cfg.incident_marks = true;
    t.settle(3);
    // One missed deadline takes the last of the twelve places.
    let mut marks = t.app.doc().unwrap().incident_marks.clone();
    assert_eq!((marks.len(), marks.pop()), (11, Some(1_326_542.0)));
    edit(&mut t, "5", &["CS[7]=100000", "Runner=50000"]);
    t.click_text("OK");
    assert!(matches!(t.app.dialog, Dialog::None));
    assert_eq!(t.app.rc.get("analysis", "cpu_budget_pct"), "5.0");
    assert_eq!(t.app.rc.get("analysis", "task_deadlines"), "CS[7]=100000\nRunner=50000");
    assert_eq!(finding(&t).as_deref(), Some(FLAGGED));
    assert_ne!(compared(&t), before, "Trace Compare counts them");
    assert_eq!(t.app.doc().unwrap().incident_marks, marks, "the timeline marks them");
    let again = BtfApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), vec![]);
    assert_eq!(again.thresholds, t.app.thresholds, "after a restart");
    assert_eq!(again.thresholds.task_deadlines_ns.len(), 2);

    // A click goes to the slice and annotates it.
    section(&mut t);
    assert!(t.part("Edit thresholds in ").is_some() && t.text("CPU budget exceeded").is_some());
    t.click_text("2.182 ms");
    let d = t.app.doc().unwrap();
    let notes: Vec<_> = d.annotations.iter().map(|m| (m.ns, m.label.as_str())).collect();
    assert_eq!(notes, [(1_697_317, "Runner[1] over deadline: 2.232 ms > 50.000 µs at 1.697 s")]);
    assert!(d.locked_segment.as_ref().is_some_and(|s| s.start == 1_697_317));
    let (lo, hi) = d.visible_range();
    assert!((lo..=hi).contains(&1_697_317.0));

    t.app.open_settings_at("Display");
    t.settle(6);
    t.click_text("Reset to Defaults");
    t.click_text("OK");
    assert_eq!((finding(&t), t.app.thresholds.clone()), (None, Default::default()));
    assert_eq!(compared(&t), before);
}

/// Esc in the text box closes the settings without applying it.
#[test]
fn esc_leaves_the_deadlines_alone() {
    let mut t = T::new(1);
    t.app.open_settings_at("Display");
    t.settle(6);
    let label = t.text("Task deadlines (ns):").unwrap();
    t.click(label + Vec2::new(100.0, 70.0));
    t.run(vec![Event::Text("Runner=50000".into())]);
    assert_eq!(t.app.settings_ui.as_ref().unwrap().deadlines, "Runner=50000");
    t.key(Key::Escape);
    if t.app.settings_ui.is_some() {
        t.key(Key::Escape);
    }
    assert!(t.app.settings_ui.is_none());
    assert_eq!(t.app.thresholds, Default::default());
}

/// Statistics tables open in the order they were filled, worst first where
/// ranked, and a header sorts up on the first click and down on the next.
#[test]
fn statistics_tables_open_ranked_and_sort_up_first() {
    let mut t = T::new(1);
    t.app.thresholds.cpu_budget_pct = 5.0;
    t.app.show_stats = true;
    t.app.right_tab = RightTab::Stats;
    t.app.stats.collapsed.insert("deadline".into(), false);
    t.app.stats.scroll_to_section("deadline");
    t.settle(6);
    // Clicked, it reads "CPU % ▲".
    let header = |t: &T| {
        let at = t.drawn.iter().find_map(|s| match s {
            egui::Shape::Text(x) if x.galley.text().starts_with("CPU %") => Some(x.pos + Vec2::new(8.0, 6.0)),
            _ => None,
        });
        at.expect("the CPU budget table")
    };
    let shares = |t: &T| {
        let head = header(t);
        let mut rows: Vec<(i32, f64)> = vec![];
        for s in &t.drawn {
            if let egui::Shape::Text(x) = s {
                let at = x.pos.y;
                let share = x.galley.text().strip_suffix('%').and_then(|v| v.parse().ok());
                if let Some(v) = share.filter(|v| *v != 5.0 && at > head.y && x.pos.x < head.x + 60.0 && x.pos.x > head.x - 60.0) {
                    rows.push((at as i32, v));
                }
            }
        }
        rows.sort_by_key(|r| r.0);
        rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
    };
    let up = |v: &[f64]| v.windows(2).all(|w| w[0] <= w[1]);
    let down = |v: &[f64]| v.windows(2).all(|w| w[0] >= w[1]);
    let opened = shares(&t);
    assert!(opened.len() > 3 && opened[0] == 13.8 && down(&opened), "{opened:?}");
    t.click(header(&t));
    let first = shares(&t);
    assert!(first[0] < 13.8 && up(&first), "{first:?}");
    t.click(header(&t));
    assert_eq!(shares(&t), opened);
}

#[test]
fn compare_tables_open_ranked_and_sort_up_first() {
    let mut t = T::new(2);
    t.app.open_trace_compare();
    t.app.compare.set_page(7); // Preemption
    t.settle(6);
    // Victim, Count A and Count B of the rows on screen.
    let rows = |t: &T| {
        let texts = |s: &egui::Shape| match s {
            egui::Shape::Text(x) => Some((x.galley.text().to_string(), x.galley.rect.translate(x.pos.to_vec2()))),
            _ => None,
        };
        let drawn: Vec<(String, Rect)> = t.drawn.iter().filter_map(texts).collect();
        let head = drawn.iter().rposition(|d| d.0 == "Victim").expect("the preemption table");
        let col = |name: &str| drawn[head..].iter().find(|d| d.0 == name).unwrap().1.center().x;
        let (a, b, gap) = (col("Count A"), col("Count B"), col("Count B") - col("Count A"));
        let mut rows = std::collections::BTreeMap::<i32, (String, i64, i64)>::new();
        for (text, r) in drawn[head..].iter().filter(|d| d.1.top() > drawn[head].1.bottom()) {
            let row = rows.entry(r.center().y as i32).or_default();
            if r.center().x < a - gap / 2.0 {
                row.0 = text.clone();
            } else if r.center().x < a + gap / 2.0 {
                row.1 = text.parse().unwrap_or(-1);
            } else if r.center().x < b + gap / 2.0 {
                row.2 = text.parse().unwrap_or(-1);
            }
        }
        rows.into_values().filter(|r| r.0.ends_with(']')).collect::<Vec<_>>()
    };
    let up = |v: Vec<i64>| v.windows(2).all(|w| w[0] <= w[1]);
    let opened = rows(&t);
    assert!(opened.len() > 8, "{opened:?}");
    assert!(up(opened.iter().map(|r| -r.1.max(r.2)).collect()), "{opened:?}");
    assert!(opened[0].1.max(opened[0].2) > 200, "{opened:?}");
    for (header, key) in [("Count A", (|r| r.1) as fn(&(String, i64, i64)) -> i64), ("Count B", |r| r.2)] {
        t.click_text(header);
        let first = rows(&t);
        assert!(up(first.iter().map(key).collect()) && first != opened, "{header}: {first:?}");
        t.click_text(header);
        let second = rows(&t);
        assert!(up(second.iter().map(|r| -key(r)).collect()) && second != first, "{header}: {second:?}");
    }
}

/// AI ▸ More… ▸ Knowledge, and the evidence's own "[Save to knowledge]".
#[test]
fn a_finding_is_saved_as_knowledge() {
    let saved = |t: &T| t.app.rc.get("ai", "user_historical_knowledge");
    let ask = Id::unique(("nb_qinput", "Save to knowledge"));
    let mut t = T::new(1);
    t.app.show_ai = true;
    t.app.right_tab = RightTab::Ai;
    t.settle(4);
    t.click_text("More…");
    t.click_text("Save current finding…");
    assert!(t.visible(ask, egui::Order::Foreground) && t.text("Save current finding…").is_none(), "the menu closes, the name is asked");
    t.key(Key::Escape);
    t.settle(3);
    assert!(!t.visible(ask, egui::Order::Foreground) && saved(&t).is_empty(), "cancelled");

    t.click_text("More…");
    t.click_text("Save current finding…");
    t.run(vec![Event::Text("Bus lock".into())]);
    t.key(Key::Enter);
    t.settle(3);
    assert!(saved(&t).contains("\"issue\": \"Bus lock\""), "{}", saved(&t));
    assert_eq!(t.app.ai.session.as_ref().unwrap().status, "Saved knowledge “Bus lock”.");

    let finding = serde_json::json!({"id": "blocking", "title": "Mutex wait", "text": "waits", "task": "CS[22]", "evidence": [{"label": "block", "time": 5}]});
    t.app.ai.session.as_mut().unwrap().evidence.add_finding(&finding, "English");
    crate::ai_panel::test_link(&mut t.app, "btfexp:save/all");
    t.settle(3);
    t.key(Key::Enter);
    t.settle(3);
    let all = btf_core::ai::evidence::knowledge::parse(&saved(&t));
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!((all[1]["task"].as_str(), all[1]["issue"].as_str()), (Some("CS[22]"), Some("Mutex wait")));
    assert_eq!(crate::ai_panel::read_ai_settings(&t.app.rc)["user_historical_knowledge"], saved(&t), "what the AI session matches with");
}

// ---------------------------------------------------------------- AI tools

/// One tool call as the model sends it, run by the app.
fn tool(t: &mut T, name: &str, arguments: serde_json::Value) -> serde_json::Value {
    let card = btf_core::ai::ui_model::ToolCard { id: "c1".into(), name: name.into(), arguments, ..Default::default() };
    crate::ai_panel::execute_tools(&mut t.app, &[card]).remove(0)
}

#[test]
fn ai_compare_tools_use_the_tabs_and_keep_the_baseline() {
    let mut t = T::new(2);
    let r = tool(&mut t, "trigger_compare", serde_json::json!({"tab_a": "1", "tab_b": "0"}));
    assert_eq!(r["message"], "Trace Compare: example-2cores.btf.gz vs example-4cores.btf.gz", "{r}");
    assert!(r["data"]["csv"].as_str().unwrap().contains("Baseline A (Trace A),example-2cores.btf.gz"));
    assert!(t.app.compare.open, "the dialog opens");
    assert_eq!(t.app.compare.picked(), (1, 0), "on the tabs the tool named");

    assert!(t.app.ai_stores.last_compare.is_none() && t.app.rc.get("ai", "baseline_profile").is_empty());
    let r = tool(&mut t, "compare_performance", serde_json::json!({}));
    assert_eq!((r["ok"].as_bool(), r["data"]["label_a"].as_str()), (Some(true), Some("example-4cores.btf.gz")), "{r}");
    assert_eq!(t.app.ai_stores.last_compare.as_ref(), Some(&r), "kept for validate_experiment and regression_localize");
    let profile: serde_json::Value = serde_json::from_str(&t.app.rc.get("ai", "baseline_profile")).expect("a stored profile");
    assert_eq!(profile["samples"], 2, "one sample per tab: {profile}");

    let r = tool(&mut t, "compare_performance", serde_json::json!({"tab_a": "0", "tab_b": "0"}));
    assert_eq!(r, serde_json::json!({"ok": false, "message": "tab_a and tab_b must name different traces"}));
    let r = tool(&mut t, "analyze_traces", serde_json::json!({}));
    assert_eq!(r["data"]["ranking"].as_array().map(Vec::len), Some(2), "{r}");
    let r = tool(&mut t, "no_such_tool", serde_json::json!({}));
    assert_eq!(r["ok"], false, "{r}");

    // With one tab there is nothing to compare.
    let mut t = T::new(1);
    let r = tool(&mut t, "regression_explain", serde_json::json!({}));
    assert_eq!(r, serde_json::json!({"ok": false, "message": "Open at least two trace tabs to compare"}));
    assert!(!t.app.compare.open);
}

#[test]
fn ai_bookmark_adds_one_annotation_and_jumps_there() {
    let mut t = T::new(1);
    let at = {
        let d = t.app.doc().unwrap();
        d.trace.time_max - (d.trace.time_max - d.trace.time_min) / 10
    };
    let before = (t.app.doc().unwrap().t0, t.app.doc().unwrap().annotations.len());
    let r = tool(&mut t, "bookmark_finding", serde_json::json!({"time": at, "kind": "root_cause", "note": "bus lock"}));
    assert_eq!(r["ok"], true, "{r}");
    let d = t.app.doc().unwrap();
    assert_eq!(d.annotations.len(), before.1 + 1);
    let a = d.annotations.iter().find(|m| m.ns == at).expect("an annotation at the time");
    assert!(!a.bookmark && a.label.ends_with("bus lock"), "{}", a.label);
    let shown = d.t0..d.t0 + t.screen.x as f64 * d.tpp;
    assert!(d.t0 != before.0 && shown.contains(&(at as f64)), "the view moved to it");

    let r = tool(&mut t, "bookmark_finding", serde_json::json!({"time": at, "kind": "root_cause", "note": "bus lock"}));
    assert_eq!(r["message"], format!("Annotation already at {at}"), "{r}");
    assert_eq!(t.app.doc().unwrap().annotations.len(), before.1 + 1, "no second one");

    // Each tool call is its own undo step, the repeated one too.
    let d = t.app.doc_mut().unwrap();
    d.undo();
    assert_eq!(d.annotations.len(), before.1 + 1);
    d.undo();
    assert_eq!(t.app.doc().unwrap().annotations.len(), before.1);
}

#[test]
fn ai_records_experiments_in_the_settings() {
    let mut t = T::new(1);
    let task = t.app.doc().unwrap().trace.tasks[0].clone();
    let r = tool(&mut t, "record_experiment_outcome", serde_json::json!({
        "change": format!("pin {task} to core 1"), "predicted": "fewer migrations", "actual": "-40% migrations", "quality": "good",
    }));
    assert_eq!(r["ok"], true, "{r}");
    let saved: serde_json::Value = serde_json::from_str(&t.app.rc.get("ai", "experiment_outcomes")).expect("stored outcomes");
    assert_eq!(saved.as_array().map(Vec::len), Some(1), "{saved}");
    let r = tool(&mut t, "investigation_memory", serde_json::json!({"action": "store", "record": {"note": "bus lock"}}));
    assert_eq!(r["ok"], true, "{r}");
    assert!(t.app.rc.get("ai", "investigation_memory").contains("bus lock"));
    let r = tool(&mut t, "find_similar_investigations", serde_json::json!({}));
    assert_eq!(r["ok"], true, "{r}");

    // After a restart nothing is loaded yet; a new record joins the saved one.
    t.app.ai_stores = Default::default();
    let r = tool(&mut t, "record_experiment_outcome", serde_json::json!({"change": "raise its priority"}));
    assert_eq!(r["ok"], true, "{r}");
    let saved: serde_json::Value = serde_json::from_str(&t.app.rc.get("ai", "experiment_outcomes")).expect("stored outcomes");
    let ids: Vec<_> = saved.as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["E1", "E2"], "{saved}");
}

/// Changing AI settings keeps the chat and what the AI saved; Reset to
/// Defaults clears them, as in the Python app.
#[test]
fn ai_records_survive_settings_changes_but_not_a_reset() {
    const RECORDS: [(&str, &str); 7] = [
        ("experiment_outcomes", r#"[{"id": "E1"}]"#),
        ("investigation_memory", r#"[{"note": "bus lock"}]"#),
        ("user_historical_knowledge", r#"[{"id": "k1"}]"#),
        ("user_investigation_templates", r#"[{"id": "t1"}]"#),
        ("baseline_profile", r#"{"samples": 3}"#),
        ("recent_templates", r#"["explain_task"]"#),
        ("template_usage", r#"{"explain_task": 3}"#),
    ];
    let chat = |t: &mut T| {
        let s = t.app.ai.session(&t.app.rc);
        (s.entries.len(), s.recent_templates.len(), s.template_usage.len())
    };
    let mut t = T::new(1);
    for (k, v) in RECORDS {
        t.app.rc.set("ai", k, v);
    }
    t.app.ai.session(&t.app.rc).entries.push(btf_core::ai::ui_model::Entry::new("user", "Why is it slow?"));
    let before = chat(&mut t);
    assert_eq!(before.0, 1);
    t.app.open_settings();
    t.settle(6);
    t.app.settings_ui.as_mut().unwrap().ai.response_language = "Spanish".into();
    t.click_text("OK");
    assert!(t.app.settings_ui.is_none());
    assert_eq!(t.app.rc.get("ai", "response_language"), "Spanish");
    for (k, v) in RECORDS {
        assert_eq!(t.app.rc.get("ai", k), v);
    }
    assert_eq!(chat(&mut t), before);

    // Cancel takes the reset back.
    t.app.open_settings();
    t.settle(6);
    t.click_text("Reset to Defaults");
    t.click_text("Cancel");
    assert_eq!((chat(&mut t), t.app.rc.get("ai", RECORDS[2].0)), (before, RECORDS[2].1.to_string()));

    t.app.open_settings();
    t.settle(6);
    t.click_text("Reset to Defaults");
    t.click_text("OK");
    for (k, _) in RECORDS {
        assert_eq!(t.app.rc.get("ai", k), "", "{k}");
    }
    assert_eq!(chat(&mut t), (0, 0, 0));
    assert_eq!(t.app.rc.get("ai", "response_language"), btf_core::ai::spec_str("default_language"));
}

/// Where the export test saves; `ask` answers the save dialog without the
/// extension, which the app adds.
fn report_path(file: &btf_core::ai::report::ExportFile) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("btf-ai-report-{}.{}", std::process::id(), file.format))
}

#[test]
fn ai_reports_are_saved_where_the_dialog_says() {
    use btf_core::ai::ui_model::{Entry, ToolCard};
    let mut t = T::new(1);
    let task = t.app.doc().unwrap().trace.tasks[0].clone();
    let batch = |t: &mut T, calls: &[(&str, serde_json::Value)]| {
        let cards: Vec<ToolCard> =
            calls.iter().map(|(n, a)| ToolCard { name: (*n).into(), arguments: a.clone(), ..Default::default() }).collect();
        let mut p = std::mem::take(&mut t.app.ai);
        let r = crate::ai_panel::execute_batch(&mut p, &mut t.app, &cards);
        t.app.ai = p;
        r
    };
    t.app.ai.save_as = Some(|f| Some(report_path(f).with_extension("").to_string_lossy().into_owned()));
    let s = t.app.ai.session(&t.app.rc);
    s.entries.push(Entry::new("user", "Why is it slow?"));
    s.entries.push(Entry::new("assistant", &format!("## Verdict\n\n**{task}** waits at jump:1234 for <b>the bus</b>.")));

    // The note is added first, although the export comes first in the reply.
    let at = t.app.doc().unwrap().trace.time_min + 7;
    let r = batch(&mut t, &[
        ("export_report", serde_json::json!({"format": "html"})),
        ("add_annotation", serde_json::json!({"time": at, "note": "bus lock seen"})),
    ]);
    let name = format!("btf-ai-report-{}.html", std::process::id());
    assert_eq!(r[0]["message"], format!("Saved html report to {name}"), "{}", r[0]);
    assert_eq!((r[1]["ok"].as_bool(), t.app.doc().unwrap().annotations.len()), (Some(true), 1), "{}", r[1]);
    let path = std::path::PathBuf::from(r[0]["path"].as_str().unwrap());
    let html = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    for want in ["example-4cores.btf.gz", "Why is it slow?", "<strong>", "bus lock seen", "&lt;b&gt;the bus&lt;/b&gt;"] {
        assert!(html.contains(want), "{want} is missing");
    }
    assert_eq!(t.app.ai.session(&t.app.rc).status, format!("Saved report to {name}"));

    let r = batch(&mut t, &[("export_investigation", serde_json::json!({}))]);
    let path = std::path::PathBuf::from(r[0]["path"].as_str().unwrap());
    let package: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(path.extension().is_some_and(|e| e == "json"));
    assert!(package.to_string().contains("1234"), "the times the reply cites: {package}");

    t.app.ai.save_as = Some(|_| None);
    let r = batch(&mut t, &[("export_report", serde_json::json!({"format": "csv"}))]);
    assert_eq!(r[0], serde_json::json!({"ok": false, "message": "Export cancelled"}));
}

// ------------------------------------------------- Statistics sections and help

impl T {
    /// The row a Statistics section starts with, as wide as the panel.
    fn section_row(&self, title: &str) -> Rect {
        let at = self.text(title).unwrap_or_else(|| panic!("{title:?} is not on screen"));
        let panel = self.screen.x - self.app.right_w;
        Rect::from_min_max(Pos2::new(panel, at.y - 11.0), Pos2::new(self.screen.x, at.y + 11.0))
    }
}

/// A section dragged by its handle goes where it is dropped, before the
/// section there, and the new order is saved.
#[test]
fn statistics_sections_can_be_dragged() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Stats;
    let first = ["cores", "health", "task_health", "anomalies"].map(String::from);
    t.app.stats.fold(&first, false, false);
    t.settle(4);
    let order = |t: &T| t.app.stats.order.iter().take(4).cloned().collect::<Vec<_>>();
    assert_eq!(order(&t), first);
    let (cores, anomalies) = ("Core Utilization (excl. IDLE/TICK)", "Timeline Anomalies");
    let grip = |t: &T, title: &str| t.section_row(title).left_center() + Vec2::new(17.0, 0.0);

    // Down, onto the fourth: it goes before it.
    let from = grip(&t, cores);
    let to = t.section_row(anomalies).center();
    t.drag(from, to - from);
    assert_eq!(order(&t), ["health", "task_health", "cores", "anomalies"]);
    // Up, onto the first.
    let from = grip(&t, anomalies);
    let to = t.section_row("Trace Health (TICK)").center();
    t.drag(from, to - from);
    assert_eq!(order(&t), ["anomalies", "health", "task_health", "cores"]);

    // The body of an open section counts too.
    t.app.stats.fold(&first[..1], true, false);
    t.settle(4);
    let from = grip(&t, "Trace Health (TICK)");
    let to = t.section_row(cores).center() + Vec2::new(0.0, 80.0);
    t.drag(from, to - from);
    assert_eq!(order(&t), ["anomalies", "task_health", "health", "cores"]);

    // Not by its title, onto itself or onto nothing.
    let title = t.section_row(anomalies).center();
    t.drag(title, Vec2::new(0.0, 44.0));
    let from = grip(&t, anomalies);
    t.drag(from, Vec2::new(60.0, 2.0));
    t.drag(from, Vec2::new(-600.0, 0.0));
    assert_eq!(order(&t), ["anomalies", "task_health", "health", "cores"]);

    t.app.stats.save(&mut t.app.rc);
    let again = crate::stats_panel::StatsPanelState::load(&t.app.rc);
    assert_eq!(again.order, t.app.stats.order, "the order is not remembered");
}

/// The height a table was dragged to is there again after a restart, within
/// Python's limits; the reset in Settings forgets it.
#[test]
fn statistics_table_heights_are_remembered() {
    let mut t = T::new(1);
    let load = |t: &T| crate::stats_panel::StatsPanelState::load(&t.app.rc).heights;
    t.app.stats.heights.insert("exec".into(), 300.4);
    t.app.stats.save(&mut t.app.rc);
    assert_eq!(t.app.rc.get("stats", "table_height_exec"), "300");
    assert_eq!(t.app.rc.get("stats", "table_height_migrations"), "162");
    let h = load(&t);
    assert_eq!((h["exec"], h["migrations"], h["cores"]), (300.0, 162.0, 235.0));
    for (id, kept, then) in [("exec", "5", 80.0), ("tasks", "5", 18.0), ("exec", "9999", 480.0), ("cores", "100", 235.0)] {
        t.app.rc.set("stats", &format!("table_height_{id}"), kept);
        assert_eq!(load(&t)[id], then, "{id} {kept}");
    }
    t.app.stats.reset_layout(None);
    t.app.stats.save(&mut t.app.rc);
    assert_eq!(load(&t)["exec"], 148.0);
}

/// "… visible" in the status bar is the time beside the task names: at the
/// zoom that fits, the whole trace.
#[test]
fn the_status_bar_shows_the_time_that_can_be_seen() {
    let mut t = T::new(1);
    t.app.doc_mut().unwrap().fit_mode = true;
    t.settle(6);
    let d = t.app.doc().unwrap();
    let want = format!("·  {} visible", btf_core::timefmt::format_time(d.span(), &d.trace.time_scale, 1));
    let shown = t.drawn.iter().filter_map(|s| match s {
        egui::Shape::Text(x) if x.galley.text().ends_with(" visible") => Some(x.galley.text().to_string()),
        _ => None,
    });
    assert_eq!(shown.collect::<Vec<_>>(), [want]);
}

/// The ⓘ of a section opens the Statistics Reference at that section.
#[test]
fn the_info_button_opens_the_reference_at_its_section() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Stats;
    let first = ["cores", "health", "task_health", "anomalies"].map(String::from);
    t.app.stats.fold(&first, false, false);
    t.settle(4);
    let id = crate::help_ref::window_id();
    let mut before = 0.0;
    for (sid, title) in [("health", "Trace Health (TICK)"), ("anomalies", "Timeline Anomalies")] {
        // The window that is open must not be over the panel.
        t.app.help.open = false;
        t.settle(2);
        let row = t.section_row(title);
        let info = t.drawn.iter().find_map(|s| match s {
            egui::Shape::Text(x) if x.galley.text() == "ⓘ" && row.contains(x.pos + x.galley.size() / 2.0) => Some(x.pos + x.galley.size() / 2.0),
            _ => None,
        });
        t.click(info.unwrap_or_else(|| panic!("no info button on {title}")));
        t.settle(6);
        assert!(t.visible(id, egui::Order::Middle), "the info button of {title} opens nothing");
        assert_eq!(t.app.help.section.as_deref(), Some(sid));
        assert!(t.app.help.offset > before + 500.0, "{sid} is at {}", t.app.help.offset);
        before = t.app.help.offset;
        assert_eq!(t.app.help.crumb().rsplit(" › ").next(), Some(title));
        assert!(!t.app.stats.collapsed.get(sid).is_some_and(|c| !c), "the click opened {title} as well");
    }
}

/// The other ways to the help windows.
#[test]
fn every_way_to_the_help_works() {
    let reference = crate::help_ref::window_id();
    let shortcuts = Id::unique("shortcuts_dialog");
    let shown = |t: &T| [reference, shortcuts, Id::unique("about_dialog")].map(|id| t.visible(id, egui::Order::Middle));
    let key = |t: &mut T, key: Key, modifiers: Modifiers| {
        t.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        t.settle(6);
    };
    let mut t = T::new(1);
    key(&mut t, Key::F1, Modifiers::SHIFT);
    assert_eq!(shown(&t), [true, false, false], "Shift+F1");
    key(&mut t, Key::Escape, Modifiers::NONE);
    assert_eq!(shown(&t), [false; 3], "Esc");
    key(&mut t, Key::F1, Modifiers::NONE);
    assert_eq!(shown(&t), [false, true, false], "F1");
    // Its banner leads to the reference and closes it.
    t.click_text("Statistics Reference — full documentation for every stat →");
    t.settle(6);
    assert_eq!(shown(&t), [true, false, false], "the banner");
    key(&mut t, Key::Escape, Modifiers::NONE);
    key(&mut t, Key::Questionmark, Modifiers::SHIFT);
    assert_eq!(shown(&t), [false, true, false], "?");
    key(&mut t, Key::Enter, Modifiers::NONE);
    assert_eq!(shown(&t), [false; 3], "Enter");
    for (item, want) in [("Statistics Reference…", [true, false, false]), ("About", [false, false, true])] {
        let mut t = T::new(1);
        t.click_text("Help");
        t.click_text(item);
        t.settle(6);
        assert_eq!(shown(&t), want, "Help ▸ {item}");
    }
}

/// In a main window too short for them, the help dialogs scroll down only.
#[test]
fn short_help_dialogs_scroll_down_only() {
    for (dialog, last) in [(Dialog::Shortcuts, "Auto-fit label column width"), (Dialog::About, "MIT License")] {
        let mut t = T::new(1);
        t.screen = Vec2::new(1500.0, 700.0);
        t.app.dialog = dialog;
        t.settle(6);
        let id = ["shortcuts_dialog", "about_dialog"].map(Id::unique).into_iter().find(|id| t.visible(*id, egui::Order::Middle)).unwrap();
        let r = t.rect(id);
        let x = |t: &T| t.text(last).unwrap_or(Pos2::ZERO).x;
        for _ in 0..12 {
            t.wheel(r.center(), Vec2::new(-80.0, -120.0), Modifiers::NONE);
        }
        t.settle(30);
        let at = t.text(last).unwrap_or_else(|| panic!("{last:?} cannot be reached"));
        assert!(r.contains(at), "{last:?} is at {at:?}, outside {r:?}");
        let before = x(&t);
        t.wheel(r.center(), Vec2::new(300.0, 0.0), Modifiers::NONE);
        t.settle(30);
        assert_eq!(x(&t), before, "it scrolls sideways");
    }
}

/// The controls of the Statistics Reference window.
#[test]
fn the_reference_window_can_be_used() {
    use crate::help_ref::Row;
    static OPENED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
    let mut t = T::new(1);
    t.app.help.opener = |s| {
        OPENED.lock().unwrap().push(s.into());
        Ok(())
    };
    t.app.open_stats_reference("health");
    t.settle(6);
    let at_health = t.app.help.offset;
    let subs = |t: &T| t.app.help.rows().into_iter().filter(|r| matches!(r, Row::Sub(..))).count();
    let sections = |t: &T| t.app.help.rows().into_iter().filter(|r| matches!(r, Row::Section(..))).count();
    assert_eq!(sections(&t), 42);

    // The list, and back and forward.
    t.click_text("Response Time");
    assert_eq!(t.app.help.section.as_deref(), Some("response"));
    let at_response = t.app.help.offset;
    assert!(at_response > at_health);
    t.click_text("←");
    assert_eq!((t.app.help.section.as_deref(), t.app.help.offset), (Some("health"), at_health));
    t.click_text("←");
    assert_eq!(t.app.help.section.as_deref(), Some("health"), "there is nothing before it");
    t.click_text("→");
    assert_eq!((t.app.help.section.as_deref(), t.app.help.offset), (Some("response"), at_response));

    // The sub-headings of a section.
    assert_eq!(subs(&t), 0);
    t.app.open_stats_reference("deadline");
    t.settle(6);
    assert!(subs(&t) > 5, "{} sub-headings", subs(&t));
    let (before, last) = (t.app.help.offset, t.app.help.rows().into_iter().rev().find(|r| matches!(r, Row::Sub(..))));
    let Some(Row::Sub(id, _)) = last else { unreachable!() };
    t.app.help.jump(&id);
    t.settle(4);
    assert!(t.app.help.offset > before + 1000.0);

    // The page goes on under the wheel, the timeline behind it stays.
    let r = t.rect(crate::help_ref::window_id());
    let was = t.app.help.offset;
    let main = t.main();
    t.wheel(r.center() + Vec2::new(150.0, 0.0), Vec2::new(0.0, 60.0), Modifiers::NONE);
    t.settle(20);
    assert!(t.app.help.offset < was, "the page does not scroll");
    assert!(t.main() == main, "what is behind the window scrolled");

    // The search looks at titles and at the text of the ⓘ.
    t.app.help.search = "jitter".into();
    let found = sections(&t);
    assert!((1..10).contains(&found), "{found} sections for jitter");
    t.app.help.search = "no such thing".into();
    assert_eq!(sections(&t), 0);
    t.app.help.search.clear();

    // The language is remembered.
    t.app.open_stats_reference("health");
    t.settle(6);
    t.click_text("EN");
    t.settle(4);
    assert_eq!(t.app.rc.get("help", "stats_ref_lang"), "zh-tw");
    assert!(t.text("追蹤健康狀態（Trace Health / TICK）").is_some(), "the Chinese page does not show the section");
    assert_eq!(crate::help_ref::HelpRef::new(&t.app.rc).lang, "zh-tw");

    // The browser gets the page, at the section.
    t.click_text("↗");
    let url = OPENED.lock().unwrap().pop().expect("nothing was opened");
    assert!(url.starts_with("file://") && url.ends_with(".html#statistics-health"), "{url}");
    let path = url.trim_start_matches("file://").split('#').next().unwrap().replace("%20", " ");
    let page = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(page.contains("statistics-health"));
}

/// Pictures of the help windows, to compare with the Python app:
/// `BTF_VIEWER_PICTURES=dir cargo test --release help_pictures -- --ignored`
#[test]
#[ignore]
fn help_pictures() {
    std::thread::scope(|s| {
        for dark in [true, false] {
            for (name, open) in [
                ("about", (|t| t.app.dialog = Dialog::About) as fn(&mut T)),
                ("shortcuts", |t| t.app.dialog = Dialog::Shortcuts),
                ("reference", |t| t.app.open_stats_reference("health")),
                ("reference_zh", |t| {
                    t.app.help.lang = "zh-tw".into();
                    t.app.open_stats_reference("health")
                }),
                ("chart", |t| {
                    t.app.open_stats_reference("deadline");
                    t.app.help.jump("deadline-analysis-flow");
                }),
                // The fourth section, held over the second.
                ("drag", |t| {
                    t.app.right_tab = RightTab::Stats;
                    t.settle(4);
                    let at = |t: &T, title: &str| t.section_row(title).left_center() + Vec2::new(17.0, 0.0);
                    let (from, to) = (at(t, "Timeline Anomalies"), at(t, "Trace Health (TICK)"));
                    t.button(from, true, PointerButton::Primary);
                    for k in 1..=8 {
                        t.run(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 8.0))]);
                    }
                }),
            ] {
                s.spawn(move || {
                    let mut t = T::at_scale(1, 2.0);
                    t.screen.y = 1200.0;
                    if t.app.dark != dark {
                        let ctx = t.ctx.clone();
                        t.app.toggle_theme(&ctx);
                    }
                    open(&mut t);
                    t.settle(10);
                    let id = match name {
                        "about" => Id::unique("about_dialog"),
                        "shortcuts" => Id::unique("shortcuts_dialog"),
                        _ => crate::help_ref::window_id(),
                    };
                    let r = if name == "drag" { Rect::from_min_max(Pos2::new(t.screen.x - t.app.right_w, 0.0), Pos2::ZERO + t.screen) } else { t.rect(id) };
                    t.picture(r, &format!("rust_{name}_{}", if dark { "dark" } else { "light" }));
                });
            }
        }
    });
}

/// Pictures of the vertical timeline, to compare with the Python app:
/// `BTF_VIEWER_PICTURES=dir cargo test --release vertical_pictures -- --ignored`
#[test]
#[ignore]
fn vertical_pictures() {
    type Setup = fn(&mut T);
    const FIT: f64 = 0.0;
    // Name, the timeline's size, its scale and first instant, the setup.
    let shots: [(&str, [f32; 2], f64, f64, Setup); 13] = [
        ("task_fit", [991.0, 838.0], FIT, 0.0, |_| {}),
        ("task_zoom", [989.0, 796.0], 2.247787610619469, 1318836.0, |_| {}),
        ("task_cursors", [989.0, 766.0], 2.247787610619469, 1318870.0, |t| place_cursors(t)),
        ("task_lock", [989.0, 766.0], 2.247787610619469, 1318870.0, |t| {
            place_cursors(t);
            let d = t.app.doc_mut().unwrap();
            d.locked_task = Some(d.trace.tasks[2].clone());
        }),
        ("core_fit", [991.0, 838.0], FIT, 0.0, |t| t.app.set_view_mode(true)),
        ("core_zoom", [989.0, 796.0], 2.247787610619469, 1318836.0, |t| t.app.set_view_mode(true)),
        ("core_end", [989.0, 796.0], 2.247787610619469, 1318836.0, |t| {
            t.app.set_view_mode(true);
            to_end(t);
        }),
        ("fit_end", [991.0, 838.0], FIT, 0.0, to_end),
        ("tag_open", [991.0, 838.0], FIT, 0.0, open_tag),
        ("tag_zoom", [989.0, 796.0], 33.73451327433628, 1093322.0, open_tag),
        ("core_tag", [989.0, 796.0], 33.73451327433628, 1093322.0, |t| {
            t.app.set_view_mode(true);
            open_tag(t);
        }),
        ("marks", [989.0, 796.0], 33.73451327433628, 1093322.0, |t| {
            let g = trace_part(t, 0.10, 0.13);
            let d = t.app.doc_mut().unwrap();
            for (id, f, label, bookmark) in [
                (1, 0.35, "first bookmark", true),
                (3, 0.5, "three", true),
                (2, 0.42, "a note about something long enough", false),
                (4, 0.6, "four", false),
            ] {
                let to = if bookmark { &mut d.bookmarks } else { &mut d.annotations };
                to.push(crate::doc::Mark { id, ns: g(f), label: label.into(), bookmark });
            }
            d.find_hits = [0.7, 0.72].map(&g).to_vec();
            d.find_marker = Some(g(0.72));
            d.incident_marks = vec![g(0.8) as f64];
            d.hover_ns = Some(g(0.77));
        }),
        ("measure", [989.0, 796.0], 33.73451327433628, 1093322.0, |t| {
            let d = t.app.doc_mut().unwrap();
            d.locked_task = Some(d.trace.tasks[3].clone());
        }),
    ];
    /// The instant a part of the way through the trace.
    fn trace_part(t: &T, from: f64, to: f64) -> impl Fn(f64) -> i64 {
        let tr = &t.app.doc().unwrap().trace;
        let at = |f: f64| tr.time_min + ((tr.time_max - tr.time_min) as f64 * f) as i64;
        let (a, b) = (at(from), at(to));
        move |f| a + ((b - a) as f64 * f) as i64
    }
    fn place_cursors(t: &mut T) {
        let g = trace_part(t, 0.40, 0.402);
        let (a, b) = (g(0.0), g(1.0));
        t.app.doc_mut().unwrap().cursors = vec![a + (b - a) / 3, a + (b - a) / 2, a + (b - a) * 5 / 9];
    }
    fn open_tag(t: &mut T) {
        t.app.doc_mut().unwrap().sti_expanded.insert("tag0_event".into());
        to_end(t);
    }
    fn to_end(t: &mut T) {
        t.app.doc_mut().unwrap().scroll_y = 1e6;
    }
    std::thread::scope(|s| {
        for (dark, theme) in [(true, "dark"), (false, "light")] {
            for (name, size, tpp, lo, setup) in shots {
                s.spawn(move || {
                    let mut t = T::at_scale(1, 2.0);
                    if t.app.dark != dark {
                        let ctx = t.ctx.clone();
                        t.app.toggle_theme(&ctx);
                    }
                    t.app.show_cpu_load = false;
                    t.app.set_vertical(true);
                    let d = t.app.doc_mut().unwrap();
                    if tpp == FIT {
                        d.zoom_fit();
                    }
                    t.settle(3);
                    let now = t.app.doc().unwrap().screen_size();
                    t.screen += Vec2::from(size) - now;
                    t.settle(3);
                    let d = t.app.doc_mut().unwrap();
                    assert_eq!(d.screen_size(), Vec2::from(size));
                    if tpp != FIT {
                        (d.fit_mode, d.tpp, d.t0) = (false, tpp, lo);
                    }
                    setup(&mut t);
                    t.settle(3);
                    let d = t.app.doc().unwrap();
                    println!("{name} {theme}: tpp {} from {} scroll {}", d.tpp, d.t0, d.scroll_y);
                    let at = t.app.tl_capture.unwrap().min;
                    t.picture(Rect::from_min_size(at, d.screen_size() + Vec2::splat(12.0)), &format!("rs_{theme}_{name}"));
                });
            }
        }
    });
}

/// Pictures of the command palette, to compare with the Python app:
/// `BTF_VIEWER_PICTURES=dir cargo test --release palette_pictures -- --ignored`
#[test]
#[ignore]
fn palette_pictures() {
    std::thread::scope(|s| {
        for (dark, theme) in [(true, "dark"), (false, "light")] {
            for (name, query, down) in [("idle", "", 0), ("recent", "", 3), ("query", "st", 0), ("none", "zzz", 0), ("end", "", 14)] {
                s.spawn(move || {
                    let mut t = T::at_scale(1, 2.0);
                    if t.app.dark != dark {
                        let ctx = t.ctx.clone();
                        t.app.toggle_theme(&ctx);
                    }
                    if name == "recent" {
                        t.app.rc.set("palette", "recent_json", r#"["compare", "fit"]"#);
                        t.app.rc.set("palette", "frequent_json", r#"{"ai": 3, "marks": 5}"#);
                    }
                    t.command(Key::K);
                    t.settle(6);
                    t.run(vec![Event::Text(query.into())]);
                    for _ in 0..down {
                        t.key(Key::ArrowDown);
                    }
                    t.settle(6);
                    let r = t.rect(Id::unique("command_palette"));
                    println!("{name} {theme}: {r:?}");
                    t.picture(Rect::from_min_size(Pos2::new(r.left() + 1.0, r.bottom() - 393.0), Vec2::new(460.0, 392.0)), &format!("rspal_{theme}_{name}"));
                });
            }
        }
    });
}

/// The command palette: typing, the arrow keys, Enter, a click, what cannot
/// run, and what it remembers.
#[test]
fn command_palette() {
    let id = Id::unique("command_palette");
    let shown = |t: &T| t.visible(id, egui::Order::Middle);
    fn open(t: &mut T, query: &str) {
        t.command(Key::K);
        t.settle(6);
        t.run(vec![Event::Text(query.into())]);
        t.settle(2);
    }
    let mut t = T::new(1);
    let grid = t.app.cfg.show_grid;

    // Typing filters and never reaches the main window; Esc closes.
    open(&mut t, "g");
    assert!(t.app.cfg.show_grid == grid && t.text("Migration & Corridor Inspector").is_some() && t.text("Marks").is_none());
    t.key(Key::Escape);
    t.settle(2);
    assert!(!shown(&t) && t.app.rc.get("palette", "recent_json").is_empty());

    // Enter runs the first line, the arrows go to another one.
    t.app.right_tab = RightTab::Stats;
    open(&mut t, "marks");
    t.key(Key::Enter);
    t.settle(3);
    assert!(!shown(&t) && t.app.right_tab == RightTab::Marks);
    assert_eq!(t.app.rc.get("palette", "recent_json"), r#"["marks"]"#);
    assert_eq!(t.app.rc.get("palette", "frequent_json"), r#"{"marks": 1}"#);
    open(&mut t, "");
    t.key(Key::ArrowUp);
    for _ in 0..3 {
        t.key(Key::ArrowDown);
    }
    t.key(Key::ArrowUp);
    t.key(Key::ArrowUp);
    // Marks was used last: the second line is Analysis Findings.
    t.key(Key::Enter);
    t.settle(6);
    assert!(!shown(&t) && t.app.analysis.dlg.is_some());
    assert_eq!(t.app.rc.get("palette", "recent_json"), r#"["analysis", "marks"]"#);
    t.app.analysis.dlg = None;
    t.settle(2);

    // One trace, no cursors: these two say so and the window stays.
    for (query, why) in [("trace compare", "Open at least two traces"), ("c1", "Place at least two cursors (C1–Cn)")] {
        open(&mut t, query);
        assert!(t.text(why).is_none());
        t.key(Key::Enter);
        t.settle(3);
        assert!(shown(&t) && t.text(why).is_some(), "{query}");
        t.key(Key::Escape);
        t.settle(2);
    }
    assert_eq!(t.app.rc.get("palette", "recent_json"), r#"["analysis", "marks"]"#);

    // A click runs a line; the × empties the field.
    t.app.doc_mut().unwrap().fit_mode = false;
    open(&mut t, "zzz");
    let r = t.rect(id);
    t.click(Pos2::new(r.right() - 28.0, r.bottom() - 363.0));
    assert!(shown(&t));
    assert!(t.text("Analysis Findings").is_some(), "all lines again");
    t.run(vec![Event::Text("fit".into())]);
    t.settle(2);
    t.click_text("Fit Trace");
    assert!(!shown(&t) && t.app.doc().unwrap().fit_mode);

    // Statistics: a section, and a preset that closes the others.
    open(&mut t, "stats: critical");
    t.key(Key::Enter);
    t.settle(3);
    assert!(t.app.right_tab == RightTab::Stats && !t.app.stats.is_collapsed("crit_path"));
    t.app.stats.pins.clear();
    open(&mut t, "smp");
    t.key(Key::Enter);
    t.settle(3);
    let opened: Vec<&str> = crate::stats_catalog::SECTIONS.iter().copied().filter(|s| !t.app.stats.is_collapsed(s)).collect();
    assert_eq!(opened, ["cores", "task_core", "core_time", "migrations", "core_pairs", "affinity"]);

    // Limit to C1–Cn with two cursors, Focus Mode, and Settings.
    t.app.limit_to_cursors = false;
    let d = t.app.doc_mut().unwrap();
    d.cursors = vec![d.trace.time_min + 1000, d.trace.time_min + 5000];
    for q in ["limit", "focus", "settings"] {
        open(&mut t, q);
        t.key(Key::Enter);
        t.settle(3);
    }
    assert!(t.app.limit_to_cursors && t.app.focus_mode && matches!(t.app.dialog, Dialog::Settings));
    // The last 8 only.
    let recent: Vec<String> = serde_json::from_str(&t.app.rc.get("palette", "recent_json")).unwrap();
    assert_eq!(recent, ["settings", "focus", "limit-scope", "preset-smp", "stats-section:crit_path", "fit", "analysis", "marks"]);
}

/// One trace, zoomed in, in the vertical layout.
fn vertical() -> T {
    let mut t = T::new(1);
    t.key(Key::V);
    t.settle(3);
    assert!(t.app.doc().unwrap().vertical);
    t
}

/// A point of the vertical timeline: along the time and across the rows.
fn vpoint(t: &T, along: f32, across: f32) -> Pos2 {
    t.app.tl_capture.unwrap().min + Vec2::new(across, along)
}

/// The instant at a distance along the time.
fn time_at(t: &T, along: f32) -> f64 {
    let d = t.app.doc().unwrap();
    d.t0 + f64::from(along - d.label_width) * d.tpp
}

#[track_caller]
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} ± {by}");
}

/// V and H, the View menu and the toolbar switch every tab, and the choice is
/// kept for the next trace. Each layout remembers its own place.
#[test]
fn the_layout_can_be_switched() {
    let mut t = T::new(2);
    let ways: [(&str, fn(&mut T, bool)); 3] = [
        ("key", |t, v| t.key(if v { Key::V } else { Key::H })),
        ("toolbar", |t, v| {
            let at = crate::demo_host::marked(&t.ctx, if v { "tb:vert" } else { "tb:horiz" }).unwrap();
            t.click(at)
        }),
        ("menu", |t, v| {
            t.click_text("View");
            t.click_text(if v { "Vertical layout" } else { "Horizontal layout" });
        }),
    ];
    for (name, switch) in ways {
        for v in [true, false] {
            switch(&mut t, v);
            t.settle(2);
            assert!(t.app.tabs.iter().all(|x| x.doc.vertical == v), "{name}");
            assert_eq!(t.app.rc.get_bool("view", "horizontal"), !v, "{name}");
        }
    }

    // The first time, the same instant stays in the middle.
    let mut t = T::new(1);
    let middle = |t: &T| {
        let d = t.app.doc().unwrap();
        time_at(t, d.vp_w / 2.0)
    };
    let (m0, view) = (middle(&t), t.app.doc().unwrap().visible_range());
    t.key(Key::V);
    t.settle(3);
    let d = t.app.doc().unwrap();
    near(middle(&t), m0, 2.0 * d.tpp);
    near(d.visible_range().1 - d.visible_range().0, view.1 - view.0, 3.0 * d.tpp);
    // Then each has a place of its own.
    let d = t.app.doc_mut().unwrap();
    d.zoom_center(3.0);
    d.pan_time_px(900.0);
    t.settle(2);
    let tall = t.app.doc().unwrap().visible_range();
    t.key(Key::H);
    t.settle(3);
    let (now, tpp) = (t.app.doc().unwrap().visible_range(), t.app.doc().unwrap().tpp);
    near(now.0, view.0, 2.0 * tpp);
    near(now.1, view.1, 2.0 * tpp);
    t.key(Key::V);
    t.settle(3);
    let (now, tpp) = (t.app.doc().unwrap().visible_range(), t.app.doc().unwrap().tpp);
    near(now.0, tall.0, 2.0 * tpp);
    near(now.1, tall.1, 2.0 * tpp);
    // The whole trace fits both.
    t.app.doc_mut().unwrap().zoom_fit();
    for k in [Key::H, Key::V] {
        t.key(k);
        t.settle(3);
        let d = t.app.doc().unwrap();
        assert!(d.at_fit() && d.scroll_y == 0.0);
        near(d.visible_range().1, d.trace.time_max as f64, 2.0 * d.tpp);
    }
}

/// The wheel, a drag, the scroll bars and the arrow keys: the time runs down,
/// the rows run to the right.
#[test]
fn the_vertical_timeline_scrolls() {
    let mut t = vertical();
    let on = vpoint(&t, 500.0, 600.0);
    let state = |t: &T| {
        let d = t.app.doc().unwrap();
        (d.t0, d.scroll_y, d.tpp)
    };
    let (t0, rows, tpp) = state(&t);
    assert_eq!(rows, 0.0);
    t.wheel(on, Vec2::new(0.0, -60.0), Modifiers::NONE);
    near(state(&t).0, t0 + 60.0 * tpp, 1.5 * tpp);
    assert_eq!(state(&t).1, 0.0);
    t.wheel(on, Vec2::new(-80.0, 0.0), Modifiers::NONE);
    near(state(&t).0, t0 + 60.0 * tpp, 1.5 * tpp);
    near(state(&t).1.into(), 80.0, 1.0);
    // Zooming keeps the instant under the pointer.
    let ns = time_at(&t, 500.0);
    t.wheel(on, Vec2::new(0.0, 60.0), Modifiers::COMMAND);
    assert!(state(&t).2 < tpp);
    near(time_at(&t, 500.0), ns, 2.0 * tpp);

    // Dragging the background takes the timeline along.
    let (t0, rows, tpp) = state(&t);
    t.drag(vpoint(&t, 20.0, 600.0), Vec2::new(-50.0, 0.0));
    near(state(&t).1.into(), f64::from(rows) + 50.0, 1.0);
    t.drag(on, Vec2::new(30.0, -70.0));
    near(state(&t).0, t0 + 70.0 * tpp, 1.5 * tpp);
    near(state(&t).1.into(), f64::from(rows) + 20.0, 1.0);

    // The rows' bar is at the bottom, the time's on the right.
    let r = Rect::from_min_size(t.app.tl_capture.unwrap().min, t.app.doc().unwrap().screen_size());
    t.app.doc_mut().unwrap().scroll_y = 0.0;
    t.settle(1);
    t.drag(Pos2::new(r.left() + 130.0, r.bottom() + 6.0), Vec2::new(4000.0, 0.0));
    let end = state(&t).1;
    assert!(end > 200.0, "{end}");
    t.click(Pos2::new(r.left() + 130.0, r.bottom() + 6.0));
    let page = end - state(&t).1;
    assert!(page > 100.0 && page <= r.width(), "a page back, not {page}");
    let t0 = state(&t).0;
    t.click(Pos2::new(r.right() + 5.0, r.bottom() - 2.0));
    near(state(&t).0, t0 + f64::from(t.app.doc().unwrap().time_px()) * tpp, 2.0 * tpp);

    // Up and Down pan the time by a fifth of the view, Left and Right the
    // rows; with Shift the former go to the next slice.
    t.app.doc_mut().unwrap().scroll_y = 0.0;
    let (t0, _, tpp) = state(&t);
    let (along, across) = (t.app.doc().unwrap().vp_w, t.app.doc().unwrap().vp_h);
    t.key(Key::ArrowDown);
    near(state(&t).0, t0 + f64::from((along * 0.2).floor()) * tpp, 1.0);
    t.key(Key::ArrowUp);
    near(state(&t).0, t0, 1.0);
    t.key(Key::ArrowRight);
    near(state(&t).1.into(), (across * 0.2).floor().into(), 0.5);
    t.key(Key::ArrowLeft);
    assert_eq!(state(&t).1, 0.0);
    for (key, forward) in [(Key::ArrowDown, true), (Key::ArrowUp, false)] {
        let d = t.app.doc().unwrap();
        let (lo, hi) = d.visible_range();
        let starts = d.trace.core_segs.values().flat_map(|s| s.iter().map(|s| s.start as f64));
        let to = if forward { starts.filter(|s| *s > hi).fold(f64::MAX, f64::min) } else { starts.filter(|s| *s < lo).fold(f64::MIN, f64::max) };
        t.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::SHIFT }]);
        t.settle(1);
        let (lo, hi) = t.app.doc().unwrap().visible_range();
        assert!(lo < to && to < hi, "{key:?}: {to} is not in {lo}–{hi}");
    }
}

/// Clicks and drags on the vertical timeline.
#[test]
fn the_vertical_timeline_takes_clicks() {
    let mut t = vertical();
    let tpp = t.app.doc().unwrap().tpp;
    // The ruler's column has no slices: a click places a cursor, a drag
    // moves it, a double-click there fits the trace.
    let ns = time_at(&t, 500.0);
    t.click(vpoint(&t, 500.0, 40.0));
    let cursors = t.app.doc().unwrap().cursors.clone();
    assert_eq!(cursors.len(), 1);
    near(cursors[0] as f64, ns, 1.5 * tpp);
    t.drag(vpoint(&t, 500.0, 300.0), Vec2::new(200.0, 90.0));
    near(t.app.doc().unwrap().cursors[0] as f64, ns + 90.0 * tpp, 1.5 * tpp);

    // The edge of the headings.
    let w = t.app.doc().unwrap().label_width;
    t.drag(vpoint(&t, w, 500.0), Vec2::new(0.0, 45.0));
    near(t.app.doc().unwrap().label_width.into(), f64::from(w) + 45.0, 0.5);

    // A heading locks its task, a slice too; the same click lets go.
    let x = crate::doc::RULER_WIDTH;
    let heading = vpoint(&t, 60.0, x + 12.0);
    t.click(heading);
    let locked = t.app.doc().unwrap().locked_task.clone().expect("a task");
    t.time += 1.0;
    t.click(heading);
    assert_eq!(t.app.doc().unwrap().locked_task, None);
    let (at, seg) = {
        let d = t.app.doc().unwrap();
        let (lo, hi) = d.visible_range();
        let s = &d.trace.seg_map_by_merge_key[&locked];
        let s = s.iter().find(|s| s.start as f64 > lo && (s.end as f64) < hi).expect("a slice in view");
        let mid = d.label_width + (((s.start + s.end) as f64 / 2.0 - d.t0) / d.tpp) as f32;
        (vpoint(&t, mid, x + 12.0), (s.start, s.end))
    };
    t.time += 1.0;
    t.click(at);
    let got = t.app.doc().unwrap().locked_segment.clone().expect("a slice");
    assert_eq!((got.mk, got.start, got.end), (locked, seg.0, seg.1));

    // Middle drag: zoom to it. A double-click on the ruler: everything.
    let (a, b) = (time_at(&t, 400.0), time_at(&t, 600.0));
    let (from, to) = (vpoint(&t, 400.0, 500.0), vpoint(&t, 600.0, 520.0));
    t.button(from, true, PointerButton::Middle);
    t.run(vec![Event::PointerMoved(to)]);
    t.button(to, false, PointerButton::Middle);
    t.settle(2);
    let d = t.app.doc().unwrap();
    let (lo, hi) = d.visible_range();
    assert!(d.tpp < tpp && lo <= a + tpp && hi >= b - tpp, "{lo}–{hi} is not {a}–{b}");
    let on = vpoint(&t, 700.0, 30.0);
    t.time += 1.0;
    for _ in 0..2 {
        t.button(on, true, PointerButton::Primary);
        t.button(on, false, PointerButton::Primary);
    }
    t.settle(2);
    assert!(t.app.doc().unwrap().at_fit());
}

/// Shift+wheel pans the time in the horizontal layout, and the larger
/// direction of a trackpad's two wins.
#[test]
fn the_wheel_follows_one_direction() {
    let mut t = T::new(1);
    let on = t.free_point(Rect::NOTHING);
    t.app.doc_mut().unwrap().scroll_y = 0.0;
    let (t0, tpp) = (t.main().t0, t.main().tpp);
    t.wheel(on, Vec2::new(0.0, -50.0), Modifiers::SHIFT);
    near(t.main().t0, t0 + 50.0 * tpp, 1.5 * tpp);
    assert_eq!(t.main().scroll_y, 0.0);
    t.wheel(on, Vec2::new(-10.0, -40.0), Modifiers::NONE);
    near(t.main().t0, t0 + 50.0 * tpp, 1.5 * tpp);
    assert!(t.main().scroll_y > 0.0);
}

/// A workspace brings the layout and its place back; the SVG has the turned
/// texts; a click in the CPU graph is at the instant it shows there.
#[test]
fn the_vertical_layout_reaches_the_rest() {
    let mut t = vertical();
    t.app.doc_mut().unwrap().scroll_y = 90.0;
    t.settle(2);
    let saved = t.app.view_payload();
    assert_eq!(saved["timelineOptions"]["orientation"], "v");
    assert_eq!((&saved["timelineViewport"]["scrollX"], &saved["timelineViewport"]["scrollY"]), (&serde_json::json!(90), &serde_json::json!(0)));
    let (lo, hi) = t.app.doc().unwrap().visible_range();
    t.key(Key::H);
    t.app.doc_mut().unwrap().zoom_fit();
    t.settle(2);
    assert_eq!(t.app.view_payload()["timelineOptions"]["orientation"], "h");
    t.app.apply_view_payload(&saved);
    t.settle(4);
    let d = t.app.doc().unwrap();
    assert!(d.vertical);
    near(d.visible_range().0, lo, 2.0 * d.tpp);
    near(d.visible_range().1, hi, 2.0 * d.tpp);
    near(d.scroll_y.into(), 90.0, 1.0);

    // CPU graph.
    t.app.doc_mut().unwrap().cursors.clear();
    t.app.show_cpu_load = true;
    t.settle(4);
    let r = t.app.cpu_capture.expect("the CPU graph");
    let d = t.app.doc().unwrap();
    let (lo, hi) = d.visible_range();
    let (left, right) = (r.left() + d.label_width, r.left() + d.screen_size().x);
    t.click(Pos2::new(left + (right - left) * 0.25, r.bottom() - 4.0));
    let c = t.app.doc().unwrap().cursors.clone();
    assert_eq!(c.len(), 1);
    near(c[0] as f64, lo + (hi - lo) * 0.25, (hi - lo) * 0.004);

    // SVG.
    let path = std::env::temp_dir().join(format!("btf_vertical_{}.svg", std::process::id()));
    for (key, turned) in [(Key::V, true), (Key::H, false)] {
        t.key(key);
        t.settle(3);
        t.app.export.svg_req = Some(path.clone());
        t.settle(2);
        let svg = std::fs::read_to_string(&path).expect("no SVG was written");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(svg.contains("transform=\"rotate("), turned, "{key:?}");
    }
}

/// The overview map is painted like Qt does: these pictures are Python's.
#[test]
fn the_overview_map_looks_like_pythons() {
    let mut t = T::new(1);
    let tag = t.app.doc().unwrap().trace.sti_channels.iter().find(|c| btf_core::names::is_tag_sti_channel(c)).unwrap().clone();
    // Name, core view, the filter, the first row and the rows' height.
    let shots = [
        ("light_task_fit", false, "", 0.0, 2904.0),
        ("dark_task_zoom", false, "", 301.0, 2904.0),
        ("dark_filter", false, "c", 58.0, 854.0),
        ("dark_core", true, "", 58.0, 8312.0),
        ("dark_core_open", true, "", 58.0, 6414.0),
        ("light_core_open", true, "", 58.0, 6414.0),
        ("dark_core_filter", true, "1", 58.0, 3060.0),
        ("dark_tag_open", false, "", 58.0, 2966.0),
        ("dark_tag_step", false, "", 58.0, 2966.0),
        ("dark_no_sti", false, "", 58.0, 2482.0),
    ];
    for (name, core, filter, row, height) in shots {
        let mut cfg = t.app.cfg.clone();
        cfg.show_sti = !name.ends_with("no_sti");
        cfg.sti_step = name.ends_with("step");
        let d = t.app.doc_mut().unwrap();
        (d.core_view, d.legend_filter) = (core, filter.into());
        (d.vp_w, d.vp_h, d.label_width) = (991.0, 836.0, 160.0);
        d.sti_expanded = name.contains("tag").then(|| tag.clone()).into_iter().collect();
        d.expanded_cores = d.trace.core_names.iter().skip(usize::from(name.contains("core_"))).cloned().collect();
        d.scroll_y = row;
        d.fit_mode = name.ends_with("fit");
        (d.tpp, d.t0) = (45.872442839951866, d.trace.time_min as f64 + 308675.0);
        if d.fit_mode {
            d.vp_h = 838.0;
            d.update_fit();
        }
        let ours = crate::navigator::test_map(d, &cfg, name.starts_with("dark"), height + 40.0);
        let file = format!("{}/testdata/navigator/{name}.png", env!("CARGO_MANIFEST_DIR"));
        let theirs = btf_core::snapshot::render::decode_png(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!((theirs.w, theirs.h), (260, 130));
        let same = |a: &[u8; 4], b: &[u8]| a[3] == b[3] && (0..3).all(|i| (i32::from(a[i]) - i32::from(b[i]) * i32::from(b[3]) / 255).abs() <= 2);
        let off: Vec<_> = ours.iter().zip(theirs.px.chunks_exact(4)).enumerate().filter(|(_, (a, b))| !same(a, b)).map(|(i, (a, b))| (i % 260, i / 260, *a, [b[0], b[1], b[2], b[3]])).collect();
        // Qt rounds the dots of the events its own way, everything else is
        // the same.
        assert!(off.len() < 200 && off.iter().all(|p| p.1 > 100), "{name}: {} pixels differ {:?}", off.len(), &off[..off.len().min(4)]);
    }
}

/// Presses and drags on the overview map go where they go in Python.
#[test]
fn the_overview_map_moves_the_view_like_pythons() {
    let mut t = T::new(1);
    let cases: serde_json::Value = serde_json::from_str(include_str!("../testdata/navigator/moves.json")).unwrap();
    let point = |v: &serde_json::Value| Vec2::new(v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32);
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 24);
    for (n, c) in cases.iter().enumerate() {
        let d = t.app.doc_mut().unwrap();
        let tmin = d.trace.time_min as f64;
        d.vertical = c["vertical"] == true;
        d.label_width = c["labels"].as_f64().unwrap() as f32;
        (d.vp_w, d.vp_h) = point(&c["size"]).into();
        d.fit_mode = false;
        d.tpp = c["tpp"].as_f64().unwrap();
        d.update_fit();
        let total_h = c["total"].as_f64().unwrap() as f32 + d.ruler();
        let mut from = &c["view"];
        for (i, step) in c["steps"].as_array().unwrap().iter().enumerate() {
            (d.t0, d.scroll_y) = (tmin + from[0].as_f64().unwrap(), point(from).y);
            // The first is a press outside the frame, the others drag it.
            let hold = (i > 0).then(|| point(&c["hold"]));
            crate::navigator::test_move(d, total_h, hold, point(&step["to"]));
            from = &step["view"];
            let px = ((d.t0 - tmin) - from[0].as_f64().unwrap()) / d.tpp;
            // In its vertical layout Python often stops on the way.
            assert!(d.vertical || px.abs() < 3.0, "case {n} step {i}: {px} pixels off in time");
            let row = point(from).y;
            assert!((d.scroll_y - row).abs() <= 1.5, "case {n} step {i}: row {}, not {row}", d.scroll_y);
        }
    }
}

impl T {
    /// The overview map on the screen, with its opacity.
    fn map(&self) -> Option<(Rect, u8)> {
        let id = self.ctx.tex_manager().read().allocated().find(|(_, m)| m.name == "overview_map").map(|(id, _)| *id)?;
        self.drawn.iter().find_map(|s| match s {
            egui::Shape::Mesh(m) if m.texture_id == id => Some((m.calc_bounds(), m.vertices[0].color.a())),
            egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id == id) => Some((r.rect, r.fill.a())),
            _ => None,
        })
    }

    fn wait(&mut self, seconds: f64) {
        self.time += seconds;
        self.settle(1);
    }
}

#[test]
fn the_overview_map_comes_and_goes() {
    for vertical in [false, true] {
        let mut t = T::new(1);
        if vertical {
            t.app.set_vertical(true);
        }
        t.wait(0.2);
        let tl = t.app.doc().unwrap().screen_size();
        let (r, a) = t.map().expect("shown with the trace");
        assert_eq!((r.size(), a), (Vec2::new(260.0, 130.0), 255));
        let left = t.app.tl_capture.unwrap().min;
        assert!(((r.max - left) - (tl - Vec2::splat(8.0))).length() < 1.0, "bottom right: {r:?}, {tl:?}");
        // It stays for 1.8 seconds, then fades within 0.35.
        t.wait(1.5);
        assert_eq!(t.map().unwrap().1, 255);
        t.wait(0.4);
        t.wait(0.2);
        let a = t.map().unwrap().1;
        assert!((150..255).contains(&a), "{a}");
        t.wait(0.2);
        t.settle(1);
        assert!(t.map().is_none());
        t.wait(5.0);
        assert!(t.map().is_none(), "nothing moved");
        // Every kind of movement brings it back, once it pauses.
        let moves: [(&str, fn(&mut BtfApp)); 4] = [
            ("zoom", |app| app.doc_mut().unwrap().zoom_center(1.5)),
            ("time", |app| app.doc_mut().unwrap().pan_time_px(40.0)),
            ("rows", |app| app.doc_mut().unwrap().scroll_y += 30.0),
            ("fit", |app| app.doc_mut().unwrap().zoom_fit()),
        ];
        for (name, go) in moves {
            go(&mut t.app);
            t.settle(1);
            assert!(t.map().is_none(), "{name}: not at once");
            t.wait(0.13);
            t.wait(0.1);
            assert_eq!(t.map().expect(name).1, 255);
            t.wait(2.0);
            t.wait(0.4);
            t.settle(1);
            assert!(t.map().is_none(), "{name}");
        }
        // Saved pictures are without it.
        t.app.doc_mut().unwrap().zoom_center(4.0);
        t.settle(1);
        t.wait(0.2);
        t.settle(2);
        assert!(t.map().is_some());
        t.command(Key::S);
        assert!(t.map().is_none());
    }
}

#[test]
fn the_overview_map_takes_the_mouse() {
    for vertical in [false, true] {
        let mut t = T::new(1);
        if vertical {
            t.app.set_vertical(true);
        }
        t.app.doc_mut().unwrap().zoom_center(3.0);
        t.settle(3);
        t.wait(0.2);
        let r = t.map().unwrap().0;
        let cursors = t.app.doc().unwrap().cursors.clone();
        // A press jumps there, and neither sets a cursor nor locks a task.
        let old = t.main().t0;
        t.click(r.min + Vec2::new(230.0, 60.0));
        let there = t.main().t0;
        assert!(there > old);
        t.click(r.min + Vec2::new(20.0, 60.0));
        assert!(t.main().t0 < there);
        // The frame can be dragged past the edge of the map, to the start
        // and to the end, and the rows go along.
        let frame = |t: &T| {
            let f = t.app.tabs[0].ix.nav.frame().map(|v| v as f32);
            r.min + Vec2::new(f[0] + f[2] / 2.0, f[1] + f[3] / 2.0)
        };
        let at = frame(&t);
        t.drag(at, Vec2::new(-400.0, 300.0));
        let d = t.app.doc().unwrap();
        assert_eq!(d.t0, d.trace.time_min as f64);
        let (y, end) = (d.scroll_y, d.trace.time_max as f64);
        assert!(y > 100.0);
        let at = frame(&t);
        t.drag(at, Vec2::new(400.0, -300.0));
        let d = t.app.doc().unwrap();
        assert!((d.visible_range().1 - end).abs() <= 2.0 * d.tpp && d.scroll_y == 0.0);
        assert_eq!(d.cursors, cursors);
        assert!(d.locked_task.is_none() && d.locked_segment.is_none() && d.hover_ns.is_none());
        // It stays while the frame is held, however long.
        let at = frame(&t);
        t.button(at, true, PointerButton::Primary);
        t.wait(9.0);
        t.wait(1.0);
        assert_eq!(t.map().unwrap().1, 255);
        t.button(at, false, PointerButton::Primary);
        t.wait(1.0);
        assert_eq!(t.map().unwrap().1, 255);
        // The right button does nothing there, the wheel is the timeline's.
        let was = t.main();
        t.button(r.center(), true, PointerButton::Secondary);
        t.button(r.center(), false, PointerButton::Secondary);
        t.settle(2);
        assert!(t.text("Clear all marks").is_none());
        let turned = |x, y| if vertical { Vec2::new(y, x) } else { Vec2::new(x, y) };
        t.wheel(r.center(), turned(60.0, 0.0), Modifiers::NONE);
        t.wheel(r.center(), turned(0.0, -60.0), Modifiers::NONE);
        assert!(t.main().t0 < was.t0 && t.main().scroll_y > was.scroll_y);
    }
}

// ------------------------------------------------- Undo of the AI's actions

/// A reply that calls tools, or one of text.
fn calls(calls: &[(&str, serde_json::Value)]) -> Result<btf_core::ai::client::ChatTurn, btf_core::ai::client::ChatError> {
    let tool_calls = calls.iter().enumerate().map(|(i, (name, a))| serde_json::json!({"id": format!("c{i}"), "name": name, "arguments": a})).collect();
    Ok(btf_core::ai::client::ChatTurn { tool_calls, ..Default::default() })
}

fn says(text: &str) -> Result<btf_core::ai::client::ChatTurn, btf_core::ai::client::ChatError> {
    Ok(btf_core::ai::client::ChatTurn { content: text.into(), ..Default::default() })
}

impl T {
    fn with_ai(tabs: usize) -> T {
        let mut t = T::new(tabs);
        for (k, v) in [("preset", "custom"), ("custom_base_url", "http://127.0.0.1:9/v1"), ("custom_model", "m")] {
            t.app.rc.set("ai", k, v);
        }
        t.app.right_tab = RightTab::Ai;
        // Room for the whole conversation.
        t.screen.y = 3000.0;
        t.settle(3);
        t
    }

    fn ask(&mut self, replies: Vec<Result<btf_core::ai::client::ChatTurn, btf_core::ai::client::ChatError>>) {
        crate::ai_panel::test_ask(&mut self.app, "why?", replies);
        self.settle(10);
    }

    fn ai_status(&self) -> &str {
        &self.app.ai.session.as_ref().unwrap().status
    }

    fn statuses(&self) -> Vec<(String, String)> {
        let s = self.app.ai.session.as_ref().unwrap();
        s.entries.iter().flat_map(|e| &e.tools).map(|t| (t.name.clone(), t.status.clone())).collect()
    }

    /// Everything the AI's actions can change.
    fn window(&self) -> String {
        let d = self.app.doc().unwrap();
        let sorted = |s: &std::collections::HashSet<String>| {
            let mut v: Vec<String> = s.iter().cloned().collect();
            v.sort();
            v
        };
        let marks = |m: &[crate::doc::Mark]| m.iter().map(|m| (m.id, m.ns, m.label.clone())).collect::<Vec<_>>();
        format!(
            "{:#?}",
            (
                (&d.cursors, marks(&d.bookmarks), marks(&d.annotations), d.next_mark_id),
                (d.core_view, d.vertical, d.fit_mode, d.tpp, d.t0.round(), d.scroll_y.round()),
                (&d.locked_task, &d.locked_segment, sorted(&d.expanded_cores), sorted(&d.cpu_collapsed)),
                (&d.legend_filter, d.migrated_only, sorted(&d.core_filter), &d.heatmap_filter),
                (self.app.limit_to_cursors, self.app.inspector.open),
            )
        )
    }
}

#[test]
fn undo_takes_back_everything_an_answer_did() {
    use serde_json::json;
    for (vertical, core) in [(false, false), (true, true)] {
        let mut t = T::with_ai(1);
        t.app.set_vertical(vertical);
        t.app.set_view_mode(core);
        let d = t.app.doc_mut().unwrap();
        let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
        d.cursors = vec![lo + span / 3, lo + span / 2];
        d.toggle_mark(lo + span / 4, true, 3);
        d.legend_filter = "CS".into();
        d.scroll_y = 12.0;
        t.settle(3);
        let before = t.window();
        let undo_steps = t.app.doc().unwrap().can_undo();
        assert!(undo_steps);
        // Three rounds, the second and the last without an action.
        t.ask(vec![
            calls(&[
                ("set_cursors", json!({"timestamps": [lo + 5, lo + span / 9]})),
                ("zoom_to_range", json!({"start_time": lo, "end_time": lo + span / 9})),
                ("set_view_mode", json!({"mode": if core { "task" } else { "core" }, "orientation": if vertical { "horizontal" } else { "vertical" }})),
            ]),
            calls(&[("search_timeline", json!({"query": "CS"}))]),
            calls(&[
                ("add_annotation", json!({"time": lo + span / 7, "note": "here"})),
                ("highlight_task", json!({"task_name_or_id": "CS[22]"})),
                ("open_corridor_inspector", json!({})),
                ("clear_marks", json!({"what": "bookmarks"})),
            ]),
            calls(&[("search_timeline", json!({"query": "CS"}))]),
            says("Because."),
        ]);
        assert!(!t.app.ai.busy(), "{}", t.ai_status());
        assert!(t.statuses().iter().all(|s| s.1 == "applied"), "{:?}", t.statuses());
        assert!(t.app.inspector.open);
        assert_ne!(t.window(), before);
        assert!(t.text("Undo last actions").is_none(), "the link is in the card");
        t.app.inspector.open = false;
        t.settle(3);
        t.click_text("Undo");
        assert_eq!(t.window(), before);
        assert_eq!(t.ai_status(), "Reverted last AI GUI actions.");
        assert!(t.text("Undo").is_none() && t.text("Undo last actions").is_none());
        for (name, status) in t.statuses() {
            assert_eq!(status, if name == "search_timeline" { "applied" } else { "undone" }, "{name}");
        }
        // Edit ▸ Undo has the marks of the answer still.
        t.app.doc_mut().unwrap().undo();
        assert_eq!(t.app.doc().unwrap().annotations.len(), 1);
    }
}

#[test]
fn undo_keeps_what_the_user_set_since() {
    use serde_json::json;
    let mut t = T::with_ai(1);
    let max = t.app.cfg.max_cursors;
    assert_eq!(max, 4);
    let d = t.app.doc_mut().unwrap();
    let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
    let at = |pct: i64| lo + span * pct / 100;
    d.cursors = vec![at(10), at(12)];
    d.toggle_mark(at(20), true, 3);
    d.toggle_mark(at(22), true, 3);
    t.settle(3);
    let cursors = |pct: &[i64]| ("set_cursors", json!({"timestamps": pct.iter().map(|p| at(*p)).collect::<Vec<_>>()}));
    let note = |pct: i64| ("add_annotation", json!({"time": at(pct), "note": "ai"}));

    // While the model thinks, and after the answer.
    t.ask(vec![calls(&[cursors(&[30, 32]), note(34)])]);
    assert!(t.app.ai.busy());
    let d = t.app.doc_mut().unwrap();
    d.add_cursor(at(40), max);
    d.toggle_mark(at(42), false, 3);
    crate::ai_panel::test_go_on(&mut t.app.ai, vec![calls(&[note(36), ("reset_view", json!({}))]), says("Done.")]);
    t.settle(10);
    assert!(!t.app.ai.busy(), "{}", t.ai_status());
    let d = t.app.doc_mut().unwrap();
    d.add_cursor(at(44), max);
    d.toggle_mark(at(46), true, 3);
    // One of the user's own, from before the answer: it stays deleted.
    d.toggle_mark(at(20), true, 3);
    let now = |t: &T| {
        let d = t.app.doc().unwrap();
        let ns = |m: &[crate::doc::Mark]| m.iter().map(|m| m.ns).collect::<Vec<_>>();
        (d.cursors.clone(), ns(&d.bookmarks), ns(&d.annotations))
    };
    let at = |pct: &[i64]| pct.iter().map(|p| at(*p)).collect::<Vec<_>>();
    let answered = now(&t);
    assert_eq!(answered, (at(&[30, 32, 40, 44]), at(&[22, 46]), at(&[34, 36, 42])));
    t.settle(3);
    t.click_text("Undo");
    assert_eq!(now(&t), (at(&[10, 12, 40, 44]), at(&[22, 46]), at(&[42])));
    let d = t.app.doc_mut().unwrap();
    d.toggle_mark(at(&[50])[0], true, 3);
    let mut ids: Vec<u64> = d.bookmarks.iter().chain(&d.annotations).map(|m| m.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 4, "every mark has its own id");
    d.undo();
    d.undo();
    assert_eq!(now(&t), answered);

    // The oldest cursors go when there are too many.
    t.ask(vec![calls(&[cursors(&[60, 62])]), says("Done.")]);
    let d = t.app.doc_mut().unwrap();
    for p in [70, 72, 74] {
        d.add_cursor(at(&[p])[0], max);
    }
    t.settle(3);
    t.click_text("Undo");
    assert_eq!(now(&t).0, at(&[44, 70, 72, 74]));
}

#[test]
fn undo_closes_what_an_answer_opened() {
    let mut t = T::with_ai(1);
    t.ask(vec![calls(&[("open_corridor_inspector", serde_json::json!({}))]), says("There.")]);
    assert!(t.app.inspector.open);
    crate::ai_panel::test_link(&mut t.app, "btfaction:undo/b1");
    t.settle(3);
    assert!(!t.app.inspector.open);
}

#[test]
fn undo_is_for_the_last_answer_that_did_something() {
    use serde_json::json;
    let mut t = T::with_ai(2);
    let (lo, span) = t.app.doc().map(|d| (d.trace.time_min, d.trace.time_max - d.trace.time_min)).unwrap();
    let zoom = |pct: i64| calls(&[("zoom_to_range", json!({"start_time": lo + span * pct / 100, "end_time": lo + span * (pct + 5) / 100}))]);
    let query = || calls(&[("search_timeline", json!({"query": "CS"}))]);
    // Nothing to undo after an answer without actions, not even the user's
    // own last change.
    t.app.doc_mut().unwrap().toggle_mark(lo + span / 5, true, 3);
    t.ask(vec![query(), says("One.")]);
    assert!(t.text("Undo").is_none());
    crate::ai_panel::test_link(&mut t.app, "btfaction:undo/b1");
    assert_eq!(t.app.doc().unwrap().bookmarks.len(), 1);
    // Failed calls did nothing either.
    t.ask(vec![calls(&[("zoom_to_range", json!({"start_time": "x"}))]), says("Two.")]);
    assert!(t.text("Undo").is_none());

    let start = t.main();
    t.ask(vec![zoom(20), says("Three.")]);
    t.ask(vec![query(), says("Four.")]);
    let third = t.main();
    assert_ne!(third, start);
    let links = |t: &T| t.drawn.iter().filter(|s| matches!(s, egui::Shape::Text(x) if x.galley.text() == "Undo")).count();
    assert_eq!(links(&t), 1, "still there for the third");
    t.ask(vec![zoom(90), says("Five.")]);
    assert_eq!(links(&t), 1, "only for the last one");
    t.click_text("Undo");
    assert_eq!(t.main(), third);
    assert!(t.text("Undo").is_none());

    // It goes to the tab the answer was about, and not once that is closed.
    t.ask(vec![zoom(40), says("Six.")]);
    t.app.active = 1;
    t.settle(3);
    let other = t.main();
    t.click_text("Undo");
    assert_eq!(t.app.active, 0);
    assert_eq!(t.main(), third);
    t.app.active = 1;
    t.settle(3);
    assert_eq!(t.main(), other);
    t.app.active = 0;
    t.settle(3);
    t.ask(vec![zoom(40), says("Seven.")]);
    assert!(t.text("Undo").is_some());
    t.app.tabs.remove(0);
    t.settle(3);
    assert!(t.text("Undo").is_none());
}

#[test]
fn undo_of_a_stopped_answer_is_a_button() {
    use serde_json::json;
    let mut t = T::with_ai(1);
    let before = t.window();
    // The model does not answer the second request.
    t.ask(vec![calls(&[("reset_view", json!({}))])]);
    assert!(t.app.ai.busy());
    assert_ne!(t.window(), before);
    assert!(t.text("Undo last actions").is_none());
    let mut p = std::mem::take(&mut t.app.ai);
    p.test_stop();
    t.app.ai = p;
    t.settle(3);
    assert!(t.text("Undo").is_none());
    t.click_text("Undo last actions");
    assert_eq!(t.window(), before);
    assert!(t.text("Undo last actions").is_none());

    // Clear forgets it.
    t.ask(vec![calls(&[("reset_view", json!({}))]), says("Done.")]);
    assert!(t.text("Undo").is_some());
    t.click_text("Clear");
    t.ask(vec![calls(&[("search_timeline", json!({"query": "CS"}))]), says("Done.")]);
    assert!(t.text("Undo").is_none());
}

/// The assistant with an answer that can be undone, one that was stopped, and
/// the overview map.
#[test]
#[ignore]
fn undo_pictures() {
    use serde_json::json;
    for dark in [true, false] {
        let mut t = T::with_ai(1);
        t.screen = SCREEN;
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        t.settle(3);
        let (lo, span) = t.app.doc().map(|d| (d.trace.time_min, d.trace.time_max - d.trace.time_min)).unwrap();
        let act = || calls(&[("zoom_to_range", json!({"start_time": lo, "end_time": lo + span / 9})), ("search_timeline", json!({"query": "CS"}))]);
        t.ask(vec![act(), says("The task waits for the **mutex** that another one holds.")]);
        t.wait(0.3);
        let name = if dark { "dark" } else { "light" };
        let all = Rect::from_min_size(Pos2::ZERO, t.screen);
        t.picture(all, &format!("undo_{name}"));
        t.ask(vec![act()]);
        let mut p = std::mem::take(&mut t.app.ai);
        p.test_stop();
        t.app.ai = p;
        t.settle(3);
        t.picture(all, &format!("undo_{name}_stopped"));
    }
}

// ------------------------------------------ marks files, baselines, tag settings

/// A file in the temporary folder that goes away with the test.
struct TempFile(std::path::PathBuf);

impl TempFile {
    fn new(name: &str) -> TempFile {
        TempFile(std::env::temp_dir().join(format!("btf-test-{}-{name}", std::process::id())))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl T {
    fn open_section(&mut self, key: &str) {
        self.app.show_stats = true;
        self.app.right_tab = RightTab::Stats;
        self.app.stats.collapsed.insert(key.into(), false);
        self.app.stats.scroll_to_section(key);
        self.settle(8);
    }

    fn status(&self) -> &str {
        self.app.status_text().unwrap_or_default()
    }

    /// Everything the last frame wrote.
    fn texts(&self) -> Vec<&str> {
        self.drawn.iter().filter_map(|s| if let egui::Shape::Text(x) = s { Some(x.galley.text()) } else { None }).collect()
    }

    /// The place of `text` in the line of `at`.
    fn text_near(&self, text: &str, at: Pos2) -> Option<Pos2> {
        self.drawn.iter().find_map(|s| match s {
            egui::Shape::Text(x) if x.galley.text() == text => {
                Some(x.galley.rect.translate(x.pos.to_vec2()).center()).filter(|q| (q.y - at.y).abs() < 2.0)
            }
            _ => None,
        })
    }

    /// The place of `text` in the timeline.
    fn timeline_text(&self, text: &str) -> Option<Pos2> {
        let r = self.app.tl_capture?;
        self.drawn.iter().find_map(|s| match s {
            egui::Shape::Text(x) if x.galley.text() == text => {
                Some(x.galley.rect.translate(x.pos.to_vec2()).center()).filter(|q| r.contains(*q))
            }
            _ => None,
        })
    }
}

#[test]
fn marks_are_exported_and_imported() {
    let mut t = T::new(1);
    let file = TempFile::new("marks.csv");
    t.app.show_marks = true;
    t.app.right_tab = RightTab::Marks;
    t.app.export_marks(Some(file.0.clone()));
    assert_eq!(t.app.dialog_text(), Some(("No Marks", "No bookmarks or annotations to export.")));
    t.app.dialog = Dialog::None;
    assert!(!file.0.exists());
    let of = |t: &T| {
        let d = t.app.doc().unwrap();
        d.bookmarks.iter().chain(&d.annotations).map(|m| (m.bookmark, m.ns, m.label.clone())).collect::<Vec<_>>()
    };
    let d = t.app.doc_mut().unwrap();
    let mark = |id, ns, label: &str, bookmark| crate::doc::Mark { id, ns, label: label.into(), bookmark };
    d.bookmarks = vec![mark(1, 1_100_000, "start, \"quoted\"", true), mark(2, 1_300_500, "", true)];
    d.annotations = vec![mark(3, 1_200_000, "=SUM(A1)", false), mark(4, 1_300_500, "línea", false)];
    d.next_mark_id = 5;
    let before = of(&t);
    t.app.export_marks(Some(file.0.clone()));
    let name = file.0.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(t.status(), format!("Marks exported → {name}"));
    let text = std::fs::read_to_string(&file.0).unwrap();
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert_eq!(lines[0], "\u{feff}\"type\",\"time\",\"us\",\"label\"");
    assert_eq!(lines[1], "\"bookmark\",\"1.100 s\",\"1100000\",\"start, \"\"quoted\"\"\"");
    assert_eq!(lines.len(), 6, "{text}");

    // They are all there: nothing is added twice.
    t.app.import_marks(Some(file.0.clone()));
    assert_eq!(t.status(), format!("Imported 0 mark(s) from {name}"));
    assert_eq!(of(&t), before);
    let d = t.app.doc_mut().unwrap();
    d.bookmarks.clear();
    d.annotations.remove(0);
    t.app.import_marks(Some(file.0.clone()));
    assert_eq!(t.status(), format!("Imported 3 mark(s) from {name}"));
    let (got, d) = (of(&t), t.app.doc().unwrap());
    assert_eq!(got.iter().map(|m| (m.0, m.1)).collect::<Vec<_>>(), before.iter().map(|m| (m.0, m.1)).collect::<Vec<_>>());
    assert_eq!((got[0].2.as_str(), got[2].2.as_str()), ("start, \"quoted\"", "'=SUM(A1)"), "Excel must not run it");
    let ids: std::collections::HashSet<_> = d.bookmarks.iter().chain(&d.annotations).map(|m| m.id).collect();
    assert_eq!(ids.len(), 4);
    t.app.doc_mut().unwrap().undo();
    assert_eq!(of(&t).len(), 1, "one step back");

    std::fs::write(&file.0, [0xff, 0xfe, 0]).unwrap();
    t.app.import_marks(Some(file.0.clone()));
    assert_eq!(t.app.dialog_text().unwrap().0, "Import Error");
}

#[test]
fn trace_compare_keeps_a_baseline() {
    let mut t = T::new(2);
    let samples = |t: &T| serde_json::from_str::<serde_json::Value>(&t.app.rc.get("ai", "baseline_profile")).map_or(0, |p| p["samples"].as_i64().unwrap());
    let press = |t: &mut T, button: &str| {
        t.click_text(button);
        let (title, text) = t.app.dialog_text().expect("an answer");
        let said = (title.to_string(), text.to_string());
        t.click_text("OK");
        assert!(matches!(t.app.dialog, Dialog::None));
        said
    };
    t.app.open_trace_compare();
    t.settle(6);
    let (title, text) = press(&mut t, "Score vs baseline");
    assert!(title == "Baseline score" && text.ends_with(" metric score(s); 0 flagged (|z|>2)"), "{title}: {text}");
    assert_eq!(samples(&t), 0, "scoring stores nothing");
    let saved = ("Baseline".to_string(), "Saved Trace A metrics as the regression baseline.".to_string());
    assert_eq!(press(&mut t, "Save baseline"), saved);
    assert_eq!(samples(&t), 1);
    assert_eq!(press(&mut t, "Save baseline"), saved);
    assert_eq!(samples(&t), 2);
    assert!(t.app.compare.open);
    let again = BtfApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), vec![]);
    assert_eq!(again.rc.get("ai", "baseline_profile"), t.app.rc.get("ai", "baseline_profile"), "after a restart");
}

#[test]
fn task_core_buttons_use_the_clicked_cell() {
    let mut t = T::new(2);
    t.open_section("task_core");
    const NONE: &str = "Select a cell for investigation actions";
    assert!(t.text(NONE).is_some());
    t.click_text("Highlight Task");
    assert!(t.app.doc().unwrap().locked_task.is_none(), "nothing is selected yet");
    // The second row's name, then its cell of the third core.
    let task = t.text("CS[10]").expect("the second row");
    t.click(task);
    assert!(t.text("Selected: CS[10]").is_some());
    // The shorter text above the table moves it.
    let task = t.text("CS[10]").unwrap();
    let second = t.text_near("2.0%", task).expect("CS[10] on Core_2");
    let mk = t.app.doc().unwrap().locked_task.clone().expect("the click selects the task");
    assert!(mk.contains("CS"), "{mk}");
    t.click(second);
    assert!(t.text("Selected: CS[10] @ Core_2").is_some(), "{:?}", t.texts());
    t.app.doc_mut().unwrap().locked_task = None;
    t.click_text("Highlight Task");
    assert_eq!(t.app.doc().unwrap().locked_task.as_ref(), Some(&mk));
    t.click_text("Filter Timeline");
    let (tasks, label) = t.app.doc().unwrap().heatmap_filter.clone().expect("a filter");
    assert_eq!((tasks.into_iter().collect::<Vec<_>>(), label.as_str()), (vec![mk.clone()], "CS[10] @ Core_2"));
    t.click_text("Show Migrations");
    t.settle(6);
    assert_eq!(t.app.stats.collapsed.get("migrations"), Some(&false));
    t.app.active = 1;
    t.open_section("task_core");
    assert!(t.text(NONE).is_some(), "another trace");
}

/// The menu of Statistics, the timeline and the plot window: what it changes
/// is seen in all of them, and is there again when the trace is opened next.
#[test]
fn tag_settings_change_what_is_shown() {
    use btf_core::plot::misc;
    const CH: &str = "tag0_event";
    let mut t = T::new(1);
    let prefs = |t: &T| misc::tag_chart_preferences(&t.app.doc().unwrap().trace, CH);
    let stored = |t: &T| t.app.rc.get("tag_representations", &crate::settings::trace_key(&t.app.doc().unwrap().path));
    let d = t.app.doc_mut().unwrap();
    d.sti_expanded.insert(CH.into());
    d.scroll_y = 1e6;
    d.zoom_fit();
    t.open_section("tags");
    assert!(t.texts().contains(&"34,832"), "the highest value: {:?}", t.texts());

    // From Statistics.
    t.click_text("UInt32 ▾");
    assert!(t.text("Unsigned integer · 0x00002FA0 → 12,192").is_some(), "{:?}", t.texts());
    assert!(t.text("Default · UInt32 / Linear / Fit range").is_some() && t.text("Reset tag name").is_none());
    t.click_text("Float32");
    assert!(t.text("Reset to default").is_none(), "the menu closes");
    assert_eq!(prefs(&t).format, "float32");
    assert_eq!(stored(&t), r#"{"tag0_event": {"format": "float32", "scale": "linear", "includeZero": false}}"#);
    assert_eq!(t.texts().iter().filter(|s| **s == "Float32 ▾").count(), 2, "Statistics and the timeline");
    assert!(t.timeline_text("4.881e-41").is_some() && t.texts().iter().filter(|s| **s == "1.16588e-41").count() > 1, "the timeline and the table");

    // From the timeline: the pill opens the menu, the name folds the row.
    let pill = t.timeline_text("Float32 ▾").expect("the pill");
    t.click(pill);
    assert!(t.text("IEEE 754 bit interpretation · 0x00002FA0 → 1.70846e-41").is_some());
    assert!(t.app.doc().unwrap().sti_expanded.contains(CH));
    t.key(Key::Escape);
    assert!(t.text("Reset to default").is_none() && prefs(&t).format == "float32");
    t.click(pill);
    t.click_text("Log₂ (signed log₂(|value|))");
    assert_eq!(prefs(&t).scale, "log2");

    // Its name.
    t.click(pill);
    t.click_text("Rename tag…");
    t.settle(4);
    t.run(vec![Event::Text("  Motor\tspeed ".into())]);
    t.settle(2);
    t.click_text("Save");
    assert_eq!(prefs(&t).alias, "Motor speed");
    assert!(t.timeline_text("▼ Motor speed").is_some(), "{:?}", t.texts());
    t.click(pill);
    t.click_text("Rename tag…");
    t.settle(4);
    t.run(vec![Event::Text("other".into())]);
    t.key(Key::Escape);
    if t.app.tag_ui.renaming() {
        t.key(Key::Escape);
    }
    assert_eq!((t.app.tag_ui.renaming(), prefs(&t).alias.as_str()), (false, "Motor speed"));

    // From the plot window, which follows.
    t.app.open_plot("tag", CH);
    t.settle(6);
    assert!(t.texts().iter().any(|s| s.starts_with("Motor speed — Value")), "{:?}", t.texts());
    t.click_text("Float32 ▾");
    t.click_text("Int32");
    t.settle(2);
    assert_eq!(prefs(&t).format, "int32");
    assert_eq!(t.texts().iter().filter(|s| **s == "Int32 ▾").count(), 3);
    assert!(t.texts().iter().filter(|s| **s == "8,320").count() >= 3, "{:?}", t.texts());
    t.app.plot.close();

    // The same file again, as after a restart.
    let path = t.app.doc().unwrap().path.clone();
    t.app.close_tab(0);
    t.app.open_file(path);
    for _ in 0..2000 {
        t.run(vec![]);
        if t.app.tabs.len() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let want = misc::TagPrefs { format: "int32".into(), scale: "log2".into(), include_zero: false, alias: "Motor speed".into() };
    assert_eq!(prefs(&t), want);

    // Reset keeps the name.
    t.open_section("tags");
    t.click_text("Int32 ▾");
    assert!(t.text("Saved for this trace").is_some());
    t.click_text("Reset to default");
    assert_eq!(prefs(&t), misc::TagPrefs { alias: "Motor speed".into(), ..Default::default() });
    t.click_text("UInt32 ▾");
    t.click_text("Reset tag name");
    assert_eq!(prefs(&t), Default::default());
}

/// A click next to the menu only closes it, and closing the trace takes the
/// menu and the dialog away.
#[test]
fn the_tag_menu_goes_away() {
    let mut t = T::new(1);
    t.open_section("tags");
    t.click_text("UInt32 ▾");
    assert!(t.text("Include zero").is_some());
    let at = t.app.tl_capture.unwrap().center();
    t.click(at);
    assert!(t.text("Include zero").is_none());
    t.click_text("UInt32 ▾");
    t.click_text("Rename tag…");
    t.settle(3);
    assert!(t.app.tag_ui.renaming());
    t.app.close_tab(0);
    t.settle(3);
    assert!(!t.app.tag_ui.renaming());
}

/// Esc closes a menu of the main window, and only then leaves the focus mode.
#[test]
fn esc_closes_a_menu_before_the_focus_mode() {
    let mut t = T::new(1);
    let d = t.app.doc_mut().unwrap();
    d.sti_expanded.insert("tag0_event".into());
    d.scroll_y = 1e6;
    t.app.toggle_focus();
    t.settle(4);
    let pill = t.timeline_text("UInt32 ▾").unwrap();
    t.click(pill);
    assert!(t.app.tag_ui.open() && t.app.focus_mode);
    t.key(Key::Escape);
    assert!(!t.app.tag_ui.open() && t.app.focus_mode);
    t.key(Key::Escape);
    assert!(!t.app.focus_mode);
}

/// Pictures to compare with the Python app's.
/// Pictures to compare with the Python app's, one thread each.
#[test]
#[ignore]
fn tag_pictures() {
    use btf_core::plot::misc::TagCommand;
    const CH: &str = "tag0_event";
    /// Shows the picture's subject and says which part of the window it is in.
    type Shot = fn(&mut T) -> Rect;
    fn around(at: Pos2, left: f32, up: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(at - Vec2::new(left, up), Vec2::new(w, h))
    }
    fn open_tag(t: &mut T) -> Pos2 {
        for c in [TagCommand::Format("float32"), TagCommand::Alias("Motor speed".into())] {
            t.app.set_tag(CH, c);
        }
        let d = t.app.doc_mut().unwrap();
        d.sti_expanded.insert(CH.into());
        d.zoom_fit();
        d.scroll_y = 1e6;
        t.settle(4);
        t.timeline_text("Float32 ▾").unwrap()
    }
    let shots: [(&str, Shot); 8] = [
        ("menu_default", |t| {
            t.open_section("tags");
            let at = t.text("UInt32 ▾").unwrap();
            t.click(at);
            around(at, 160.0, 70.0, 460.0, 420.0)
        }),
        ("menu_float", |t| {
            let at = open_tag(t);
            t.click(at);
            around(at, 130.0, 90.0, 700.0, 460.0)
        }),
        ("timeline", |t| {
            let at = open_tag(t);
            around(at, 130.0, 100.0, 700.0, 250.0)
        }),
        ("rename", |t| {
            let at = open_tag(t);
            t.click(at);
            t.click_text("Rename tag…");
            t.settle(5);
            t.rect(Id::unique("tag_rename")).expand(8.0)
        }),
        ("plot", |t| {
            open_tag(t);
            t.app.open_plot("tag", CH);
            t.settle(6);
            t.rect(Id::unique("metrics_plot_dialog"))
        }),
        ("section", |t| {
            open_tag(t);
            t.open_section("tags");
            around(t.text("Tag Analysis").unwrap(), 80.0, 20.0, 460.0, 160.0)
        }),
        ("task_core", |t| {
            t.open_section("task_core");
            let row = t.text("CS[10]").unwrap();
            t.click(t.text_near("2.0%", row).unwrap());
            t.settle(3);
            around(t.text("Task × Core").unwrap(), 80.0, 20.0, 460.0, 260.0)
        }),
        ("vertical", |t| {
            t.app.set_vertical(true);
            t.settle(3);
            let at = open_tag(t);
            around(at, 200.0, 180.0, 400.0, 420.0)
        }),
    ];
    std::thread::scope(|s| {
        for (dark, theme) in [(true, "dark"), (false, "light")] {
            for (name, shot) in shots {
                s.spawn(move || {
                    let mut t = T::at_scale(1, 2.0);
                    if t.app.dark != dark {
                        let ctx = t.ctx.clone();
                        t.app.toggle_theme(&ctx);
                    }
                    let part = shot(&mut t);
                    t.picture(part, &format!("{theme}_{name}"));
                });
            }
        }
    });
}

/// What a restart, or opening a trace again, brings back.
fn kept(t: &T) -> (Vec<crate::doc::Mark>, Vec<crate::doc::Mark>, u64, Vec<i64>, bool, (String, bool, Vec<String>)) {
    let d = t.app.doc().unwrap();
    let mut cores: Vec<String> = d.core_filter.iter().cloned().collect();
    cores.sort();
    (d.bookmarks.clone(), d.annotations.clone(), d.next_mark_id, d.cursors.clone(), d.fit_mode, (d.legend_filter.clone(), d.migrated_only, cores))
}

impl T {
    /// Quits and starts again, with the tabs of the last time.
    fn restart(mut self) -> T {
        let n = self.app.tabs.len();
        eframe::App::on_exit(&mut self.app, None);
        T::started(n)
    }

    /// A start that opens `n` tabs from the settings file.
    fn started(n: usize) -> T {
        let mut t = T::fresh();
        for _ in 0..2000 {
            t.run(vec![]);
            if t.app.tabs.len() == n && t.app.loading.is_none() && t.app.queue.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(t.app.tabs.len(), n, "the session did not come back");
        t.settle(3);
        t
    }

    /// The settings file as another start would read it.
    fn on_disk(&self, section: &str) -> usize {
        crate::settings::Rc::load().section(section).len()
    }
}

/// `_restore_session_tabs`, `_load_trace_state`, `_load_tab_view_state`.
#[test]
fn a_restart_brings_marks_and_zoom_back() {
    let near = |a: f64, b: f64, d: &Doc| (a - b).abs() <= d.tpp;
    let mut t = T::new(2);
    let d = t.app.doc_mut().unwrap();
    let (lo, hi) = (d.trace.time_min, d.trace.time_max);
    let at = |k: i64| lo + (hi - lo) * k / 100;
    d.toggle_mark(at(42), true, 3);
    d.toggle_mark(at(44), false, 3);
    d.annotations[0].label = "größe \"x\" 50%".into();
    d.cursors = vec![at(60), at(30)];
    d.legend_filter = "CS".into();
    d.migrated_only = true;
    d.core_filter = d.trace.core_names.iter().take(2).cloned().collect();
    d.zoom_to_range(at(40) as f64, at(45) as f64);
    t.settle(3);
    let (before, view) = (kept(&t), t.app.doc().unwrap().visible_range());
    assert!(!before.4 && before.2 == 3 && before.0.len() + before.1.len() == 2);

    let mut t = t.restart();
    assert_eq!(t.app.active, 0, "the tab that was in front");
    assert_eq!(kept(&t), before);
    let d = t.app.doc().unwrap();
    assert!(near(d.visible_range().0, view.0, d) && near(d.visible_range().1, view.1, d), "{:?} {view:?}", d.visible_range());
    assert!(!d.can_undo() && !t.app.limit_to_cursors, "a fresh start, Statistics not limited");
    t.app.active = 1;
    t.settle(3);
    let other = kept(&t);
    assert!(other.0.is_empty() && other.3.is_empty() && other.4 && other.5.0.is_empty(), "each trace has its own: {other:?}");
    assert_eq!((t.on_disk("trace_state"), t.on_disk("tab_view")), (1, 1), "nothing to keep of the other one");

    // The other tab in front, and the first one shown whole again.
    let d = &mut t.app.tabs[0].doc;
    d.zoom_fit();
    d.cursors.clear();
    d.legend_filter.clear();
    d.migrated_only = false;
    d.core_filter.clear();
    let mut t = t.restart();
    assert_eq!(t.app.active, 1);
    assert_eq!(t.on_disk("tab_view"), 0);
    t.app.active = 0;
    t.settle(3);
    assert!(kept(&t).4 && kept(&t).0 == before.0 && kept(&t).1 == before.1);
}

/// Marks are safe without a proper end, but a drag or typing is one change.
#[test]
fn marks_are_saved_when_they_change() {
    let mut t = T::new(1);
    let ns = t.app.doc().unwrap().trace.time_min + 1000;
    assert_eq!(t.on_disk("trace_state"), 0);
    let free = t.free_point(Rect::NOTHING);
    t.run(vec![Event::PointerMoved(free), Event::PointerButton { pos: free, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    t.app.doc_mut().unwrap().toggle_mark(ns, true, 3);
    t.settle(2);
    assert_eq!(t.on_disk("trace_state"), 0, "the mouse button is still down");
    t.run(vec![Event::PointerButton { pos: free, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    t.settle(2);
    assert_eq!(t.on_disk("trace_state"), 1);
    // The app is gone without `on_exit`.
    let marks = kept(&t).0;
    drop(t);
    let mut t = T::new(1);
    assert_eq!(kept(&t).0, marks);
    // Removed ones stay away.
    t.app.doc_mut().unwrap().bookmarks.clear();
    t.settle(2);
    assert_eq!(t.on_disk("trace_state"), 0);
}

/// A closed trace opens as it was left.
#[test]
fn a_closed_trace_opens_as_it_was() {
    let mut t = T::new(2);
    let d = t.app.doc_mut().unwrap();
    let (path, ns) = (d.path.clone(), d.trace.time_min + 5000);
    d.cursors = vec![ns];
    d.toggle_mark(ns, false, 3);
    t.settle(2);
    let (before, view) = (kept(&t), t.app.doc().unwrap().visible_range());
    assert!(!before.4);
    t.app.close_tab(0);
    t.settle(2);
    t.app.open_file(path);
    for _ in 0..2000 {
        t.run(vec![]);
        if t.app.tabs.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    t.settle(3);
    let d = t.app.doc().unwrap();
    assert!(kept(&t) == before && (d.visible_range().0 - view.0).abs() <= d.tpp, "{:?} {before:?}", kept(&t));
}

impl T {
    /// The texts of the status bar, left to right.
    fn status_texts(&self) -> Vec<(String, Rect)> {
        fn texts(s: &egui::Shape, to: &mut Vec<(String, Rect)>) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, to)),
                egui::Shape::Text(t) => to.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
                _ => {}
            }
        }
        let mut all = vec![];
        // Not what the panels above have scrolled out of view.
        for s in self.clipped.iter().filter(|s| s.clip_rect.top() >= self.screen.y - 40.0) {
            texts(&s.shape, &mut all);
        }
        all.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        all
    }

    fn status_text(&self, starts: &str) -> Rect {
        let all = self.status_texts();
        all.iter().find(|t| t.0.trim_start().starts_with(starts)).unwrap_or_else(|| panic!("no {starts:?} in {all:?}")).1
    }

    /// Cursors, all filters and a search: a full status bar.
    fn fill_status_bar(&mut self, cursors: usize, filters: bool) {
        let d = self.app.doc_mut().unwrap();
        let (lo, hi) = (d.trace.time_min, d.trace.time_max);
        d.cursors = [60, 30, 1, 80, 45, 70, 15, 55][..cursors].iter().map(|k| lo + (hi - lo) * k / 100).collect();
        d.migrated_only = filters;
        d.core_filter = if filters { d.trace.core_names.iter().take(2).cloned().collect() } else { Default::default() };
        d.find_query = if filters { "CS".into() } else { String::new() };
        crate::panels::recompute_find(d);
        // No hint of the first second in the way.
        self.app.startup = std::time::Instant::now() - Duration::from_secs(60);
        self.settle(3);
    }
}

/// Each part of the status bar has its own place at every width.
#[test]
fn the_status_bar_never_overlaps() {
    let mut t = T::new(1);
    t.app.cfg.max_cursors = 8;
    for w in [800.0, 1100.0, 1300.0, 1500.0, 2200.0] {
        t.screen.x = w;
        for cursors in [0, 1, 2, 3, 4, 8] {
            for filters in [false, true] {
                for message in [false, true] {
                    t.app.status_msg = None;
                    if message {
                        t.app.status("Showing all tasks, and a message that is rather long for this bar", 600_000);
                    }
                    t.fill_status_bar(cursors, filters);
                    let all = t.status_texts();
                    let at = format!("{w} px, {cursors} cursors, filters {filters}, message {message}: {all:?}");
                    for p in all.windows(2) {
                        assert!(p[0].1.right() <= p[1].1.left() + 0.5, "{:?} runs into {:?} at {at}", p[0].0, p[1].0);
                    }
                    assert!(all.first().unwrap().1.left() >= 0.0 && all.last().unwrap().1.right() <= w, "{at}");
                    // The times of the cursors are whole, or not there.
                    let times = all.iter().filter(|t| t.0.starts_with('C') && t.0.contains(": ")).filter(|t| !t.0.starts_with("Core"));
                    assert!(times.clone().all(|t| t.0.ends_with(" s") || t.0.ends_with(" ms")), "{at}");
                    if w >= 1500.0 && !filters && !message {
                        assert_eq!(times.count(), cursors, "{at}");
                    }
                }
            }
        }
    }
}

/// What the parts of the status bar do.
#[test]
fn the_status_bar_works() {
    let mut t = T::new(1);
    t.app.status_msg = None;
    t.screen.x = 2200.0;
    t.fill_status_bar(3, true);
    let order = ["example-4cores", "No task selected", "Caution", "C3: ", "C2: ", "C1: ", "Δ1=", "Task: Migrated only ×", "Core: 2 of 4 ×", "Scope C1-C3", "Find ", "STI", "Grid"];
    let x: Vec<f32> = order.iter().map(|s| t.status_text(s).left()).collect();
    assert!(x.is_sorted(), "Python's order: {x:?}");

    t.click(t.status_text("Task: Migrated").center());
    assert!(!t.app.doc().unwrap().migrated_only && !t.app.doc().unwrap().core_filter.is_empty());
    t.click(t.status_text("Core: 2 of 4").center());
    assert!(t.app.doc().unwrap().core_filter.is_empty());
    t.app.right_tab = RightTab::Legend;
    t.click(t.status_text("Find ").center());
    assert!(t.app.right_tab == RightTab::Find);
    let grid = t.app.cfg.show_grid;
    t.click(t.status_text("Grid").center());
    assert!(t.app.cfg.show_grid != grid);

    // C2 is in view after a click, and gone after one on its "x".
    let c2 = t.app.doc().unwrap().cursors[1];
    let at = t.status_text("C2: ");
    t.click(at.center());
    let (a, b) = t.app.doc().unwrap().visible_range();
    assert!((a..b).contains(&(c2 as f64)));
    t.click(Pos2::new(at.right() + 8.0 + 9.0, at.center().y));
    assert!(!t.app.doc().unwrap().cursors.contains(&c2) && t.app.doc().unwrap().cursors.len() == 2);

    // Short of room, only the names are left; they still work.
    t.screen.x = 800.0;
    t.fill_status_bar(4, false);
    assert!(t.status_texts().iter().any(|x| x.0 == "C4"), "{:?}", t.status_texts());
    let c1 = t.app.doc().unwrap().cursors[0];
    t.click(t.status_text("C1").center());
    let (a, b) = t.app.doc().unwrap().visible_range();
    assert!((a..b).contains(&(c1 as f64)));
    t.click(t.status_text("Caution").center());
    assert!(matches!(t.app.dialog, Dialog::Health));
    t.app.dialog = Dialog::None;

    // While a trace loads, and with none.
    let path = t.app.doc().unwrap().path.clone();
    t.app.close_tab(0);
    t.settle(2);
    let texts = |t: &T| t.status_texts().into_iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(texts(&t), ["  No file loaded", "No task selected", "STI", "Grid", "—"]);
    t.app.open_file(path);
    t.run(vec![]);
    t.run(vec![]);
    assert!(texts(&t)[0].starts_with("  Loading example-4cores"), "{:?}", texts(&t));
    let (load, cancel) = (t.status_text("Loading"), t.status_text("Cancel"));
    assert!(load.right() < cancel.left() && cancel.right() < t.status_text("No task").left());
}

#[test]
#[ignore]
fn status_bar_pictures() {
    let mut t = T::new(1);
    t.app.cfg.max_cursors = 8;
    for dark in [true, false] {
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        for (cursors, filters, w) in [(0, false, 1500.0), (1, false, 1500.0), (2, false, 1100.0), (2, false, 1500.0), (3, false, 1100.0), (3, false, 1500.0), (3, false, 2200.0), (4, false, 1500.0), (8, false, 1100.0), (8, false, 800.0), (2, true, 1500.0), (2, true, 2200.0)] {
            t.screen.x = w;
            t.app.status_msg = None;
            t.fill_status_bar(cursors, filters);
            let name = format!("bar_{}_{cursors}_{}_{w}", if dark { "d" } else { "l" }, if filters { "f" } else { "n" });
            t.picture(Rect::from_min_max(Pos2::new(0.0, t.screen.y - 26.0), t.screen.to_pos2()), &name);
        }
    }
    t.app.status("Showing all tasks, and a message that is rather long for this bar", 600_000);
    t.screen.x = 1500.0;
    t.fill_status_bar(3, false);
    t.picture(Rect::from_min_max(Pos2::new(0.0, t.screen.y - 26.0), t.screen.to_pos2()), "bar_msg");
}

/// Pictures of the Marks page, as `g5/py_marks.py` takes them of the Python one.
#[test]
#[ignore = "draws pictures"]
fn marks_page_pictures() {
    for dark in [true, false] {
        let mut t = T::new(1);
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        t.app.cfg.max_cursors = 4;
        t.app.show_marks = true;
        t.app.right_tab = RightTab::Marks;
        t.settle(4);
        let c = if dark { "d" } else { "l" };
        let shot = |t: &mut T, name: &str| {
            t.settle(4);
            let r = t.app.panels.marks.page_rect();
            t.picture(r, &format!("{c}_{name}"));
            println!("{name} {r:?}");
        };
        let d = t.app.doc().unwrap();
        let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
        let at = |f: f64| lo + (span as f64 * f) as i64;
        let d = t.app.doc_mut().unwrap();
        (d.cursors, d.bookmarks, d.annotations) = Default::default();
        shot(&mut t, "empty");
        t.app.doc_mut().unwrap().cursors = vec![at(0.5)];
        shot(&mut t, "one");
        let d = t.app.doc_mut().unwrap();
        d.cursors = vec![at(0.6), at(0.3), at(0.4)];
        d.toggle_mark(at(0.42), true, 3);
        d.toggle_mark(at(0.2), false, 3);
        d.annotations[0].label = "slow here".into();
        shot(&mut t, "full");
        let d = t.app.doc_mut().unwrap();
        d.core_filter = [0, 2].iter().map(|i| d.trace.core_names[*i].clone()).collect();
        shot(&mut t, "filter");
    }
}

/// The Marks page: jump, remove, rename, the core chips, and Delete on a
/// picked mark.
#[test]
fn the_marks_page_works() {
    let mut t = T::new(1);
    t.app.cfg.max_cursors = 4;
    t.app.show_marks = true;
    t.app.right_tab = RightTab::Marks;
    let d = t.app.doc_mut().unwrap();
    (d.cursors, d.bookmarks, d.annotations) = Default::default();
    let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
    let at = |f: f64| lo + (span as f64 * f) as i64;
    d.zoom_to_range(at(0.05) as f64, at(0.06) as f64);
    d.cursors = vec![at(0.6), at(0.3)];
    d.toggle_mark(at(0.42), true, 3);
    d.toggle_mark(at(0.2), false, 3);
    t.settle(4);
    let time = |ns: i64| btf_core::timefmt::format_time_web(ns as f64, "us", 3);
    let mid = |t: &T| {
        let (a, b) = t.app.doc().unwrap().visible_range();
        (a + b) / 2.0
    };
    let near = |t: &T, ns: i64| (mid(t) - ns as f64).abs() < span as f64 * 0.001;

    // The page's own texts, not the status bar's: the first ones drawn there.
    let page = t.app.panels.marks.page_rect();
    let on_page = |t: &T, s: &str| {
        t.drawn.iter().filter_map(|x| match x {
            egui::Shape::Text(g) if g.galley.text() == s => Some(g.galley.rect.translate(g.pos.to_vec2()).center()),
            _ => None,
        }).find(|p| page.contains(*p)).unwrap_or_else(|| panic!("{s:?} is not on the page"))
    };
    t.click(on_page(&t, &time(at(0.6))));
    t.settle(3);
    assert!(near(&t, at(0.6)), "a cursor's time jumps to it");
    t.click(on_page(&t, &time(at(0.42))));
    t.settle(3);
    assert!(near(&t, at(0.42)), "a mark's row jumps to it");

    // Delete takes the picked mark away; undo brings it back.
    t.key(Key::Delete);
    t.settle(3);
    assert!(t.app.doc().unwrap().bookmarks.is_empty());
    assert_eq!(t.app.doc().unwrap().annotations.len(), 1);
    t.app.doc_mut().unwrap().undo();
    assert_eq!(t.app.doc().unwrap().bookmarks.len(), 1);

    // Core chips: one off, "All" brings every core back.
    let cores = t.app.doc().unwrap().trace.core_names.clone();
    t.settle(3);
    let chip = |t: &T, s: &str| {
        let row = on_page(t, "Cores").y;
        t.drawn.iter().filter_map(|x| match x {
            egui::Shape::Text(g) if g.galley.text() == s => Some(g.galley.rect.translate(g.pos.to_vec2()).center()),
            _ => None,
        }).find(|p| page.contains(*p) && (p.y - row).abs() < 6.0)
    };
    assert!(chip(&t, "All").is_none());
    t.click(chip(&t, "1").unwrap());
    t.settle(3);
    let on = t.app.doc().unwrap().core_filter.clone();
    assert!(on.len() == cores.len() - 1 && !on.contains(&cores[1]));
    t.click(chip(&t, "All").unwrap());
    t.settle(3);
    assert!(t.app.doc().unwrap().core_filter.is_empty());

    // An empty name of a bookmark becomes its time again.
    let d = t.app.doc_mut().unwrap();
    let (id, ns) = (d.bookmarks[0].id, d.bookmarks[0].ns);
    d.rename_mark(true, id, "  here ", 3);
    assert_eq!(d.bookmarks[0].label, "here");
    d.rename_mark(true, id, " ", 3);
    assert_eq!(d.bookmarks[0].label, format!("Bookmark @{}", time(ns)));
}

/// A session saved here opens here again, and the one Python wrote does too.
#[test]
fn a_session_is_exported_and_imported() {
    let mut t = T::new(2);
    let file = TempFile::new("a-session.json");
    t.app.cfg.max_cursors = 4;
    let d = t.app.doc_mut().unwrap();
    let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
    let at = |f: f64| lo + (span as f64 * f) as i64;
    (d.cursors, d.bookmarks, d.annotations) = Default::default();
    d.cursors = vec![at(0.6), at(0.3)];
    d.toggle_mark(at(0.4), true, 3);
    d.toggle_mark(at(0.5), false, 3);
    d.annotations[0].label = "ligne é".into();
    d.zoom_to_range(at(0.25) as f64, at(0.65) as f64);
    d.core_filter = [d.trace.core_names[0].clone()].into();
    d.find_query = "Runner".into();
    let name = btf_core::export::basename(&d.path).to_string();
    t.settle(3);
    let seen = t.app.doc().unwrap().visible_range();
    t.app.export_session(Some(file.0.clone()));
    let short = file.0.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(t.status(), format!("Session exported → {short}"));
    let text = std::fs::read_to_string(&file.0).unwrap();
    assert!(text.starts_with("{\n  \"version\": 3,\n  \"traceName\": ") && text.ends_with("}\n"), "{}", &text[..80]);
    assert!(text.contains("ligne \\u00e9"));

    let d = t.app.doc_mut().unwrap();
    (d.cursors, d.bookmarks, d.annotations) = Default::default();
    d.core_filter.clear();
    d.find_query.clear();
    d.zoom_fit();
    t.settle(3);
    t.app.import_session(Some(file.0.clone()));
    t.settle(4);
    assert_eq!(t.status(), format!("Session imported from {short}"));
    let d = t.app.doc().unwrap();
    assert_eq!(d.cursors, vec![at(0.6), at(0.3)]);
    assert_eq!((d.bookmarks.len(), d.annotations[0].label.as_str(), d.core_filter.len(), d.find_query.as_str()), (1, "ligne é", 1, "Runner"));
    let got = d.visible_range();
    assert!((got.0 - seen.0).abs() < 2.0 * d.tpp && (got.1 - seen.1).abs() < 2.0 * d.tpp, "{got:?} {seen:?}");

    // Into another trace: it says so.
    t.app.active = 1 - t.app.active;
    t.settle(2);
    let other = btf_core::export::basename(&t.app.doc().unwrap().path).to_string();
    t.app.import_session(Some(file.0.clone()));
    assert_eq!(t.status(), format!("Session imported from {short} — it is for \"{name}\" (current: {other})"));

    for (text, why) in [("[1]", "Invalid session file"), ("{\"version\": 9}", "Unsupported session version: 9"), ("{", "EOF")] {
        std::fs::write(&file.0, text).unwrap();
        t.app.dialog = Dialog::None;
        t.app.import_session(Some(file.0.clone()));
        let (title, body) = t.app.dialog_text().unwrap();
        assert!(title == "Import Session" && body.contains(why), "{body}");
    }
}

// ------------------------------------------ The timeline's right-click menu

impl T {
    /// Opens the timeline's menu on a slice (`Some`: found, not opened there).
    fn segment_menu(&mut self) -> Pos2 {
        let area = Rect::from_min_max(Pos2::new(320.0, 166.0), Pos2::new(1100.0, 800.0));
        for y in 0..(area.height() / 7.0) as i32 {
            for x in 0..(area.width() / 53.0) as i32 {
                let at = area.min + Vec2::new(x as f32 * 53.0, y as f32 * 7.0);
                self.run(vec![Event::PointerMoved(at)]);
                self.button(at, true, PointerButton::Secondary);
                self.button(at, false, PointerButton::Secondary);
                self.settle(2);
                if self.text("Zoom to this segment").is_some() {
                    return at;
                }
                self.key(Key::Escape);
                self.settle(1);
            }
        }
        panic!("no slice in reach");
    }

    fn menu_rect(&self) -> Rect {
        let id = self.ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Foreground).last().unwrap().id);
        self.rect(id)
    }

    /// Three cursors, a bookmark and an annotation.
    fn mark_up(&mut self) {
        self.app.cfg.max_cursors = 4;
        let d = self.app.doc_mut().unwrap();
        // Each core's row is full of slices.
        d.core_view = true;
        (d.cursors, d.bookmarks, d.annotations, d.investigation, d.notebook_history) = Default::default();
        let (lo, span) = (d.trace.time_min, d.trace.time_max - d.trace.time_min);
        let at = |f: f64| lo + (span as f64 * f) as i64;
        d.cursors = vec![at(0.6), at(0.3), at(0.4)];
        d.add_mark(at(0.42), true, 3);
        d.add_mark(at(0.2), false, 3);
        self.settle(2);
    }
}

/// Draws the menu for a look beside Python's.
#[test]
#[ignore]
fn timeline_menu_pictures() {
    for (dark, ai) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut t = T::new(1);
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        t.app.rc.set("ai", "enabled", if ai { "true" } else { "false" });
        t.mark_up();
        t.segment_menu();
        // Nothing under the pointer.
        t.run(vec![Event::PointerGone]);
        t.settle(20);
        let name = format!("menu_{}{}_2", if dark { "d" } else { "l" }, if ai { "" } else { "_off" });
        let r = t.menu_rect();
        println!("{name} {r:?}");
        t.picture(r, &name);
    }
}

/// The entries of the menu that ask the AI or fill the notebook.
#[test]
fn the_timeline_menu_works() {
    let mut t = T::with_ai(1);
    t.app.rc.set("ai", "enabled", "true");
    t.screen = SCREEN;
    t.mark_up();

    // The region between the outer cursors, in the notebook.
    t.segment_menu();
    t.click_text("Add region to investigation");
    t.settle(4);
    let range = t.app.doc().unwrap().cursor_range().unwrap();
    let marks = |t: &T| t.app.doc().unwrap().investigation.as_ref().map(|i| i["bookmarks"].as_array().unwrap().clone()).unwrap_or_default();
    let b = marks(&t);
    assert_eq!(b.len(), 1);
    assert_eq!(b[0]["type"], "observation");
    assert!(b[0]["title"].as_str().unwrap().starts_with("Region ") && b[0]["title"].as_str().unwrap().contains(" – "));
    assert_eq!(b[0]["refs"][0]["range"], serde_json::json!({"start": range.0, "end": range.1}));
    let dlg = t.app.nb.dlg.as_ref().unwrap();
    assert!(dlg.open && dlg.investigation()["bookmarks"].as_array().unwrap().len() == 1);

    // Another one while the notebook is open: it takes it over, so the next
    // edit there keeps it.
    t.app.add_region_to_investigation();
    t.settle(2);
    assert_eq!(t.app.nb.dlg.as_ref().unwrap().investigation()["bookmarks"].as_array().unwrap().len(), 2);
    t.app.nb.dlg.as_mut().unwrap().open = false;
    t.settle(2);
    assert!(t.app.nb.dlg.is_none());
    assert_eq!(marks(&t).len(), 2);

    // A bookmark where one is already: a second one, and the Marks page.
    let n = t.app.doc().unwrap().bookmarks.len();
    let at = t.segment_menu();
    let ns = t.app.tabs[0].ix.ctx_ns;
    let when = btf_core::timefmt::format_time(ns as f64, &t.app.doc().unwrap().trace.time_scale, t.app.cfg.time_decimals);
    t.click_text(&format!("Add Bookmark here  ({when})"));
    t.settle(2);
    assert_eq!(t.app.doc().unwrap().bookmarks.len(), n + 1);
    assert!(t.app.right_tab == RightTab::Marks);

    // The question about the slice, as Python composes it.
    t.run(vec![Event::PointerMoved(at)]);
    t.segment_menu();
    let ix = &t.app.tabs[0].ix;
    let (seg, ns) = (ix.ctx_seg.clone().unwrap(), ix.ctx_ns);
    t.click_text("Ask AI about this event");
    t.settle(2);
    assert!(t.app.right_tab == RightTab::Ai);
    let s = t.app.ai.session.as_ref().unwrap();
    assert!(!s.entries.is_empty(), "{} / {}", s.status, s.input);
    let name = btf_core::names::task_display_name(&seg.task);
    let want = btf_core::ai::prompt::ask_event(&name, &seg.core, ns, seg.start, seg.end);
    assert_eq!(s.entries[0].text, want);
    for part in [name.as_str(), &seg.core, &ns.to_string(), &seg.start.to_string(), &seg.end.to_string()] {
        assert!(want.contains(part) && !want.contains('{'), "{part} is not in {want}");
    }
}

/// Without the AI, its entries are grey and do nothing.
#[test]
fn the_timeline_menu_without_ai() {
    let mut t = T::new(1);
    t.app.rc.set("ai", "enabled", "false");
    t.mark_up();
    for entry in ["Ask AI about this event", "Explain this region with AI"] {
        t.segment_menu();
        let at = t.text(entry).unwrap();
        t.run(vec![Event::PointerMoved(at)]);
        t.settle(60);
        assert!(t.text(crate::timeline_menu::AI_OFF).is_some(), "it says why");
        t.click(at);
        t.settle(2);
        assert!(t.text(entry).is_some(), "the menu stays");
        assert!(t.app.right_tab != RightTab::Ai && t.app.ai.session.as_ref().is_none_or(|s| s.entries.is_empty()));
        t.key(Key::Escape);
        t.settle(2);
    }
}

/// An open notebook goes with the trace in front, and what is written in it
/// stays with its own trace.
#[test]
fn the_notebook_follows_the_trace() {
    let mut t = T::new(2);
    t.app.active = 0;
    t.settle(2);
    t.mark_up();
    t.app.add_region_to_investigation();
    t.settle(4);
    let marks = |t: &T, i: usize| t.app.tabs[i].doc.investigation.as_ref().map(|v| v["bookmarks"].as_array().unwrap().clone());
    let owner = |t: &T| t.app.nb.dlg.as_ref().map(|d| d.owner);
    let ids = [t.app.tabs[0].doc.id, t.app.tabs[1].doc.id];
    assert_eq!(owner(&t), Some(ids[0]));

    // A note being typed is saved when the other trace comes to the front.
    t.app.nb.dlg.as_mut().unwrap().select_step("evidence");
    t.settle(3);
    let id = marks(&t, 0).unwrap()[0]["id"].as_str().unwrap().to_string();
    let edit = Id::unique(("nb_edit", format!("ev_note:{id}").as_str()));
    t.ctx.memory_mut(|m| m.request_focus(edit));
    t.settle(2);
    t.run(vec![Event::Text("too long".into())]);
    t.settle(1);
    t.app.tabs[1].doc.investigation = None;
    t.app.active = 1;
    t.settle(4);
    assert_eq!(marks(&t, 0).unwrap()[0]["note"], "too long");
    assert_eq!(marks(&t, 1), None, "the other trace has no notebook");
    assert_eq!(owner(&t), None);

    // Back again, it is there; on a trace with its own, that one is.
    t.app.active = 0;
    t.settle(3);
    assert_eq!(owner(&t), Some(ids[0]));
    t.app.active = 1;
    t.settle(3);
    t.app.open_investigation_notebook();
    t.settle(3);
    assert_eq!(owner(&t), Some(ids[1]));
    assert_eq!(marks(&t, 1).unwrap().len(), 0);
    assert_eq!(marks(&t, 0).unwrap().len(), 1);

    // Closed by the user, it stays closed.
    t.app.nb.dlg.as_mut().unwrap().open = false;
    t.settle(2);
    t.app.active = 0;
    t.settle(3);
    assert_eq!(owner(&t), None);

    // Its trace is closed: the notebook goes too.
    t.app.open_investigation_notebook();
    t.settle(3);
    t.app.close_tab(0);
    t.settle(3);
    assert_eq!(t.app.nb.dlg.as_ref().map(|d| d.owner), Some(ids[1]));
}

/// An answer with diagrams, as a model writes them.
const DIAGRAMS: &str = r#"**Leading explanation:** SM[46] is blocked by SM[47] while it holds the mutex.

```mermaid
flowchart LR
  A["SM[46]"] -->|waits| B["SM[47]"]
  B -->|runs on| C["Core_1"]
  C --> D["Preempted by CS[8] jump:1380000"]
  B --> A
```

Then the messages between them:

sequenceDiagram
participant L as SM[46]
participant H as SM[47]
L->>H: take mutex
Note over H: holds it for 3 ms
H-->>L: give

Unsupported:

```mermaid
pie title Load
  "Core_0" : 40
```
"#;

impl T {
    /// The menu of the AI conversation, opened at `at`.
    fn log_menu(&mut self, at: Pos2) {
        self.button(at, true, PointerButton::Secondary);
        self.button(at, false, PointerButton::Secondary);
        self.settle(3);
    }
}

/// Draws the answer in the file BTF_VIEWER_ANSWER.
#[test]
#[ignore]
fn ai_answer_pictures() {
    let answer = std::env::var("BTF_VIEWER_ANSWER").ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or(DIAGRAMS.into());
    for dark in [true, false] {
        let mut t = T::with_ai(1);
        t.screen = Vec2::new(1800.0, 1800.0);
        t.app.rc.set("ai", "enabled", "true");
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        t.ask(vec![calls(&[("query_statistics", serde_json::json!({"section": "tasks"})), ("query_statistics", serde_json::json!({"section": "cores"})), ("highlight_task", serde_json::json!({"task": "none"}))]), says(&answer)]);
        t.settle(20);
        let all: Vec<_> = t.app.ai.session.as_ref().unwrap().entries.iter().map(btf_core::ai::report::entry_value).collect();
        if let Ok(dir) = std::env::var("BTF_VIEWER_PICTURES") {
            std::fs::write(std::path::Path::new(&dir).join("answer.json"), serde_json::to_string(&all).unwrap()).unwrap();
        }
        if let Some(p) = t.text("▸ Tool Usage · 3 calls / 2 tools") {
            t.click(p);
        }
        t.run(vec![Event::PointerGone]);
        t.settle(20);
        let page = Rect::from_min_max(Pos2::new(t.screen.x - 446.0, 180.0), Pos2::new(t.screen.x - 40.0, 1600.0));
        t.picture(page, &format!("answer_{}", if dark { "d" } else { "l" }));
    }
}

/// Draws the AI conversation, its menu and the diagram window.
#[test]
#[ignore]
fn ai_log_pictures() {
    for dark in [true, false] {
        let mut t = T::with_ai(1);
        t.screen = Vec2::new(1800.0, 1100.0);
        t.app.rc.set("ai", "enabled", "true");
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        let c = if dark { "d" } else { "l" };
        t.screen.y = 1800.0;
        t.ask(vec![says(DIAGRAMS)]);
        t.settle(5);
        // For Python to draw the same.
        let all: Vec<_> = t.app.ai.session.as_ref().unwrap().entries.iter().map(btf_core::ai::report::entry_value).collect();
        if let Ok(dir) = std::env::var("BTF_VIEWER_PICTURES") {
            std::fs::write(std::path::Path::new(&dir).join("ailog.json"), serde_json::to_string(&all).unwrap()).unwrap();
        }
        let at = t.text("Then the messages between them:").unwrap();
        t.run(vec![Event::PointerGone]);
        t.settle(20);
        let page = Rect::from_min_max(Pos2::new(at.x - 120.0, at.y - 260.0), Pos2::new(t.screen.x, at.y + 420.0));
        t.picture(page, &format!("ailog_{c}_1"));
        t.picture(Rect::from_min_size(Pos2::ZERO, t.screen), &format!("ailog_{c}_all"));
        t.log_menu(at);
        t.run(vec![Event::PointerGone]);
        t.settle(20);
        let r = t.menu_rect();
        println!("menu {r:?}");
        t.picture(r, &format!("logmenu_{c}_1"));
        t.key(Key::Escape);
        t.app.ai.diagram = Some(crate::ai_diagram::Zoom::new("flowchart LR\nB --> C[Core_1]\nC --> A[late jump:1380000]".into()));
        t.settle(5);
        t.run(vec![Event::PointerGone]);
        t.settle(20);
        let close = t.text("Close").unwrap();
        println!("close {close:?}");
        t.picture(Rect::from_min_max(Pos2::new(close.x - 940.0, close.y - 380.0), Pos2::new(close.x + 60.0, close.y + 40.0)), &format!("zoom_{c}"));
    }
}

/// A diagram in an answer: its nodes, its links and the larger view.
#[test]
fn diagrams_in_an_answer() {
    let mut t = T::with_ai(1);
    t.ask(vec![says(&DIAGRAMS.replace("Preempted by CS[8]", "Late").replace("  B --> A\n", "").replace("  B -->|runs on| C[\"Core_1\"]\n  C -->", "  B[\"Core_1\"] -->"))]);
    t.settle(3);
    // The labels of both, and the one that cannot be drawn as text.
    for s in ["waits", "Core_1", "take mutex", "holds it for 3 ms", "give", "pie title Load\n  \"Core_0\" : 40"] {
        assert!(t.text(s).is_some(), "{s:?} is drawn");
    }
    // A click on a core, on a node with a time and on a link of the row.
    let mark = |t: &T| t.app.doc().unwrap().annotations.iter().map(|a| a.label.clone()).collect::<Vec<_>>();
    t.app.doc_mut().unwrap().annotations.clear();
    let node = t.text("Late jump:1380000").unwrap();
    t.click(node);
    t.settle(2);
    assert_eq!(mark(&t), ["AI jump:1380000"]);
    t.app.doc_mut().unwrap().annotations.clear();
    let link = t.part("jump:1380000 · ").unwrap();
    t.click(link);
    t.settle(2);
    assert_eq!(mark(&t).len(), 1);
    assert!(t.app.ai.diagram.is_none());

    // A click beside the nodes opens it larger; the wheel makes it larger still.
    t.click(node + Vec2::new(0.0, -35.0));
    t.settle(4);
    assert!(t.app.ai.diagram.is_some());
    // In front: the diagram of the window, whose links follow it.
    let find = |t: &T, s: &str| t.drawn.iter().filter_map(|x| if let egui::Shape::Text(g) = x { (g.galley.text() == s).then(|| (g.pos, g.galley.size())) } else { None }).collect::<Vec<_>>();
    let wide = |t: &T| find(t, "waits").iter().map(|x| x.1.x).fold(0.0, f32::max);
    let before = wide(&t);
    let over = find(&t, "waits").into_iter().max_by(|a, b| a.1.x.total_cmp(&b.1.x)).unwrap().0;
    t.wheel(over, Vec2::new(0.0, 60.0), Modifiers::NONE);
    assert!((wide(&t) / before - 1.15).abs() < 0.03, "{} {before}", wide(&t));
    // A node there acts, and the window stays.
    t.app.doc_mut().unwrap().locked_task = None;
    let (at, size) = find(&t, "Core_1").into_iter().max_by(|a, b| a.1.x.total_cmp(&b.1.x)).unwrap();
    t.click(at + size / 2.0);
    t.settle(2);
    assert!(t.app.ai.diagram.is_some() && t.app.doc().unwrap().core_view);
    t.click_text("Close");
    t.settle(2);
    assert!(t.app.ai.diagram.is_none());
}

/// The right-click menu of the AI conversation.
#[test]
fn the_ai_log_menu() {
    let mut t = T::with_ai(1);
    t.app.rc.set("ai", "enabled", "true");
    t.ask(vec![says("The task is blocked by SM[47] while it holds the mutex.\n\nSecond line.")]);
    t.settle(3);
    let line = "The task is blocked by SM[47] while it holds the mutex.";
    let at = t.text(line).unwrap();

    // Nothing selected: "Ask AI" and "Copy" are grey.
    t.log_menu(at);
    t.copied.clear();
    for s in ["Ask AI…", "Copy"] {
        t.click_text(s);
        t.settle(2);
        assert!(t.text("Copy conversation").is_some(), "{s} is grey, so the menu stays");
    }
    assert!(t.copied.is_empty());
    t.click_text("Copy conversation");
    t.settle(2);
    assert!(t.text("Copy conversation").is_none(), "the menu closes");
    assert!(t.copied[0].starts_with("# BTFViewer — AI Conversation\n\n_Saved ") && t.copied[0].contains("## Your prompt\n\nwhy?\n") && t.copied[0].contains(line), "{}", t.copied[0]);
    assert_eq!(t.ai_status(), "Copied to clipboard.");

    // Part of a line selected: it stays so while the menu is open.
    t.drag(at - Vec2::new(80.0, 0.0), Vec2::new(180.0, 0.0));
    t.copied.clear();
    t.log_menu(at);
    let label = t.drawn.iter().find_map(|s| if let egui::Shape::Text(x) = s { x.galley.text().strip_prefix("Ask AI (").map(String::from) } else { None }).expect("the selection is offered");
    t.click_text("Copy");
    t.settle(2);
    let text = t.copied.pop().unwrap();
    assert!(line.contains(&text) && text.contains("blocked by"), "{text:?}");
    assert_eq!(format!("Ask AI ({label}"), btf_core::ai::ui_model::ask_ai_selection_menu_label(&text));
    // Asked about it, the model gets just that.
    t.drag(at - Vec2::new(80.0, 0.0), Vec2::new(180.0, 0.0));
    t.log_menu(at);
    t.app.ai.replies = Some([says("Yes.")].into());
    t.click_text(&format!("Ask AI ({label}"));
    t.settle(5);
    let entries = &t.app.ai.session.as_ref().unwrap().entries;
    assert_eq!(entries.iter().filter(|e| e.role == "user").map(|e| e.text.clone()).collect::<Vec<_>>(), ["why?".to_string(), text]);

    // A selection elsewhere is not offered.
    t.wait(1.0);
    t.click_text("Your prompt");
    t.settle(2);
    let at = t.text(line).unwrap();
    t.log_menu(at);
    let entry = t.drawn.iter().find_map(|s| if let egui::Shape::Text(x) = s { x.galley.text().starts_with("Ask AI").then(|| x.galley.text().to_string()) } else { None });
    assert_eq!(entry.as_deref(), Some("Ask AI…"));

    // Saved as each of the three; a name without an ending gets one.
    let dir = std::env::temp_dir().join(format!("btf_ai_log_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (item, kind, start) in [("Save As Markdown…", "md", "# BTFViewer — AI Conversation"), ("Save As Text…", "txt", "BTFViewer — AI Conversation\nSaved "), ("Save As HTML…", "html", "<!DOCTYPE html>")] {
        let at = t.text(line).unwrap();
        if t.text(item).is_none() {
            t.log_menu(at);
        }
        let d = dir.clone();
        t.app.ai.save_chat = Some(Box::new(move |name| {
            assert!(name.starts_with("ai-conversation-") && name.ends_with(&format!(".{kind}")), "{name}");
            Some(d.join("talk").to_string_lossy().into_owned())
        }));
        t.click_text(item);
        t.settle(2);
        let text = std::fs::read_to_string(dir.join(format!("talk.{kind}"))).unwrap();
        assert!(text.starts_with(start) && text.contains("blocked by SM[47]"), "{text}");
        assert_eq!(t.ai_status(), format!("Saved conversation to talk.{kind}"));
    }
    // It cannot be written.
    let bad = dir.join("none").join("x.md").to_string_lossy().into_owned();
    std::fs::remove_dir_all(&dir).unwrap();
    t.log_menu(at);
    let to = bad.clone();
    t.app.ai.save_chat = Some(Box::new(move |_| Some(to.clone())));
    t.click_text("Save As Text…");
    t.settle(2);
    let (title, text) = t.app.dialog_text().unwrap();
    assert!(title == "Save failed" && text.starts_with("Could not write file:\n[Errno 2] No such file or directory: '") && text.contains("x.md"), "{title} {text}");
    t.app.dialog = Dialog::None;
    t.settle(2);

    // The language box, and an empty conversation.
    t.log_menu(at);
    t.click_text("Language…");
    t.settle(3);
    assert!(t.app.ai.lang_dialog.is_some());
    t.key(Key::Escape);
    t.settle(2);
    t.log_menu(at);
    // The toolbar has a "Clear", too: the menu's is drawn last.
    t.click_text("Clear");
    t.settle(3);
    assert!(t.app.ai.session.as_ref().unwrap().entries.is_empty());
    t.log_menu(at);
    assert!(t.text("Copy conversation").is_none(), "no menu without a conversation");
}

/// Every page of Settings.
#[test]
#[ignore]
fn settings_pictures() {
    let pages = |dark: bool| {
        let mut t = T::new(1);
        if let Some(pt) = std::env::var("BTF_VIEWER_UI_PT").ok().and_then(|s| s.parse().ok()) {
            t.app.set_ui_font_pt(pt);
            t.app.apply_theme(&t.ctx.clone());
        }
        // A sign-in preset has some more rows.
        if let Ok(preset) = std::env::var("BTF_VIEWER_AI_PRESET") {
            t.app.rc.set("ai", "preset", preset);
        }
        if t.app.dark != dark {
            let ctx = t.ctx.clone();
            t.app.toggle_theme(&ctx);
        }
        t.settle(3);
        for (page, _) in crate::settings_dialog::PAGES {
            t.app.open_settings_at(page);
            t.settle(4);
            let r = t.ctx.memory(|m| m.area_rect(egui::Id::unique("settings_dialog"))).unwrap();
            t.picture(r, &format!("settings_{page}_{}", if dark { "dark" } else { "light" }));
            t.key(Key::Escape);
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| pages(true));
        pages(false);
    });
}

/// The whole window with each page of the right panel, to compare with the
/// Python app's; also with a larger font.
#[test]
#[ignore]
fn main_window_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.app.doc_mut().unwrap().fit_mode = true;
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                for tab in [RightTab::Stats, RightTab::Marks, RightTab::Find, RightTab::Legend, RightTab::Ai] {
                    t.app.right_tab = tab;
                    t.settle(8);
                    let r = Rect::from_min_size(Pos2::ZERO, t.screen);
                    t.picture(r, &format!("main_{}_{pt}_{}", if dark { "dark" } else { "light" }, tab.title().replace(' ', "_")));
                }
            });
        }
    });
}

impl T {
    /// The place of `text` in the panel at the right.
    fn side_text(&self, text: &str) -> Option<Pos2> {
        let left = self.screen.x - self.app.right_w - 60.0;
        self.drawn.iter().find_map(|s| match s {
            egui::Shape::Text(x) if x.galley.text() == text => Some(x.galley.rect.translate(x.pos.to_vec2()).center()).filter(|p| p.x > left && p.y < self.screen.y - 40.0),
            _ => None,
        })
    }

    fn click_side(&mut self, text: &str) {
        let at = self.side_text(text).unwrap_or_else(|| panic!("{text:?} is not in the panel: {:?}", self.texts()));
        self.click(at);
    }
}

/// The Find page: the examples, the counter, stepping, the clear button and
/// the hints.
#[test]
fn the_find_page_works() {
    const EMPTY: &str = "Enter a task name, annotation, or migration to search.";
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Find;
    t.settle(3);
    assert!(t.side_text(EMPTY).is_some());
    t.click_side("IDLE");
    let n = t.app.doc().unwrap().find_hits.len();
    assert!(n > 2 && t.app.doc().unwrap().find_query == "IDLE" && t.side_text(EMPTY).is_none());
    assert!(t.side_text(&format!("1 / {n}")).is_some(), "{:?}", t.texts());
    let marked = |t: &T| t.app.doc().unwrap().find_marker;
    assert_eq!(marked(&t), None, "not before the first step");
    t.click_side("›");
    let first = marked(&t).expect("a step shows a match");
    t.click_side("›");
    let second = marked(&t).unwrap();
    assert!(second > first);
    t.click_side("‹");
    assert_eq!(marked(&t), Some(first));

    // An example leaves the text cursor behind the text; Enter is the next.
    t.click(t.side_text("IDLE").unwrap() + Vec2::new(60.0, 0.0));
    t.key(Key::Enter);
    assert_eq!(marked(&t), Some(second));
    t.command(Key::A);
    t.run(vec![Event::Text("no such task".into())]);
    t.settle(2);
    assert!(t.side_text("No matches in the current Scope. Try a different Match mode.").is_some());
    assert!(!t.texts().iter().any(|s| s.starts_with("1 / ")), "{:?}", t.texts());

    // The clear button brings the first page back.
    let clear = t.drawn.iter().find_map(|s| match s {
        egui::Shape::Circle(c) if c.fill == hex(0x4D4D4D) => Some(c.center),
        _ => None,
    });
    t.click(clear.expect("the clear button"));
    assert!(t.app.doc().unwrap().find_query.is_empty() && t.side_text(EMPTY).is_some());

    // Without a trace, what is typed stays.
    t.app.close_tab(0);
    t.settle(3);
    t.click(t.side_text("Find task, annotation, migration…").unwrap());
    t.run(vec![Event::Text("TICK".into())]);
    t.settle(3);
    assert!(t.side_text("TICK").is_some() && t.side_text(EMPTY).is_none());
}

/// The Legend page: a click selects and unselects, the text and the box
/// filter, and a filter of the Core-Pair table can be taken away.
#[test]
fn the_legend_page_works() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Legend;
    t.settle(3);
    let locked = |t: &T| t.app.doc().unwrap().locked_task.clone();
    let tasks = t.app.doc().unwrap().trace.tasks.clone();
    let label = |t: &T, i: usize| t.app.doc().unwrap().trace.task_label(&tasks[i]);
    let (one, two) = (label(&t, 2), label(&t, 3));
    t.click_side(&one);
    assert_eq!(locked(&t).as_ref(), Some(&tasks[2]));
    t.click_side(&two);
    assert_eq!(locked(&t).as_ref(), Some(&tasks[3]));
    t.click_side(&two);
    assert_eq!(locked(&t), None, "the second click takes it back");
    t.click_side(&one);
    t.click(t.side_text("Tasks").unwrap() + Vec2::new(150.0, 0.0));
    assert_eq!(locked(&t), None, "a click beside the tasks, too");
    // The timeline shows the task under the mouse.
    let marks = |t: &T| t.drawn.iter().filter(|s| matches!(s, egui::Shape::Rect(b) if b.fill.a() == 35)).count();
    t.run(vec![Event::PointerMoved(Pos2::new(400.0, 5.0))]);
    t.settle(2);
    assert_eq!(marks(&t), 0);
    t.run(vec![Event::PointerMoved(t.side_text(&one).unwrap())]);
    t.settle(2);
    assert_eq!(marks(&t), 1);

    // A selected task that is out of sight is scrolled into the list.
    let last = tasks.len() - 1;
    assert!(t.side_text(&label(&t, last)).is_none());
    t.app.doc_mut().unwrap().locked_task = Some(tasks[last].clone());
    t.settle(30);
    assert!(t.side_text(&label(&t, last)).is_some(), "{:?}", t.texts());

    t.click(t.side_text("Filter tasks...").unwrap());
    t.run(vec![Event::Text("no such task".into())]);
    t.settle(3);
    assert!(t.side_text("No tasks match the current filter.").is_some());
    t.command(Key::A);
    t.key(Key::Delete);
    t.click_side("Migrated tasks only");
    assert!(t.app.doc().unwrap().migrated_only);
    t.click_side("Migrated tasks only");

    let some: std::collections::HashSet<String> = tasks[2..4].iter().cloned().collect();
    t.app.doc_mut().unwrap().heatmap_filter = Some((some, "Core_0 → Core_1".into()));
    t.settle(3);
    assert!(t.side_text("Migration: Core_0 → Core_1 (2)").is_some(), "{:?}", t.texts());
    t.click_side("Clear");
    assert!(t.app.doc().unwrap().heatmap_filter.is_none());
}

/// The core filter hides what ran on no core that is left, in the Task view
/// as well.
#[test]
fn the_core_filter_hides_rows() {
    use crate::timeline::{build_rows, RowKind};
    let mut t = T::new(1);
    let rows = |t: &T| build_rows(t.app.doc().unwrap(), &t.app.cfg).0.iter().filter(|r| matches!(r.kind, RowKind::Task { .. })).count();
    let all = rows(&t);
    let d = t.app.doc_mut().unwrap();
    assert!(!d.core_view);
    let core = d.trace.core_names[1].clone();
    let ran = |d: &crate::doc::Doc, mk: &str| d.trace.seg_map_by_merge_key[mk].iter().any(|s| *s.core == *core);
    let want = d.trace.tasks.clone().iter().filter(|mk| ran(d, mk)).count();
    d.core_filter = [core.clone()].into();
    assert!(want > 0 && want < all, "{want} of {all}");
    assert_eq!(rows(&t), want);
}

/// A click on a hidden kind of sections, and "Show all" beside the search.
#[test]
fn hidden_sections_come_back() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Stats;
    t.settle(3);
    assert!(t.side_text("Show all").is_none() && t.side_text("Core Utilization (excl. IDLE/TICK)").is_some());
    t.click_side("Overview  3");
    assert!(t.side_text("Core Utilization (excl. IDLE/TICK)").is_none(), "{:?}", t.texts());
    t.click_side("Show all");
    assert!(t.side_text("Core Utilization (excl. IDLE/TICK)").is_some() && t.side_text("Show all").is_none());
}

/// The buttons above the core pairs act on the row that was clicked.
#[test]
fn core_pair_buttons_use_the_clicked_row() {
    const NONE: &str = "Select a core pair for investigation actions";
    let mut t = T::new(1);
    t.open_section("core_pairs");
    assert!(t.side_text(NONE).is_some(), "{:?}", t.texts());
    t.click_side("Filter Timeline");
    assert!(t.app.doc().unwrap().heatmap_filter.is_none(), "nothing is selected yet");
    let row = t.texts().iter().find(|s| s.starts_with("Core_") && s.contains('→')).map(|s| s.to_string());
    let from = row.unwrap_or_else(|| "Core_0".into());
    t.click_side(&from);
    t.settle(3);
    assert!(t.side_text(NONE).is_none() && t.app.stats.pair_sel.is_some(), "{:?}", t.texts());
    let (a, b) = t.app.stats.pair_sel.clone().unwrap();
    t.click_side("Filter Timeline");
    let (tasks, label) = t.app.doc().unwrap().heatmap_filter.clone().expect("a filter");
    assert!(!tasks.is_empty() && label.contains(&a) && label.contains(&b), "{label}");
}

/// The AI page before and after the first question, and the line above the
/// question box.
#[test]
fn the_ai_page_works() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Ai;
    t.settle(4);
    assert!(t.side_text("Start Investigation").is_some() && t.side_text("Analysis Findings").is_some());
    assert!(t.side_text("This trace has a single core — not applicable.").is_none());

    // The line can be dragged; its place is kept.
    let kept = |t: &T| t.app.rc.get("ai", "split_bottom").parse::<i32>().unwrap_or(80);
    assert_eq!(kept(&t), 80);
    let line = t.app.ai.handle_at.expect("the line");
    t.drag(line, Vec2::new(0.0, -70.0));
    assert_eq!(kept(&t), 150);
    let line = t.app.ai.handle_at.unwrap();
    t.drag(line, Vec2::new(0.0, 300.0));
    assert_eq!(kept(&t), 64, "not smaller than it can be used");

    let answer = btf_core::ai::client::ChatTurn { content: "CS[7] is the busiest task.".into(), ..Default::default() };
    crate::ai_panel::test_ask(&mut t.app, "Which task is busiest?", vec![Ok(answer)]);
    for _ in 0..200 {
        t.run(vec![]);
        if !t.app.ai.busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    t.settle(4);
    assert!(t.side_text("Start Investigation").is_none(), "only before the first question");
    assert!(t.side_text("Analysis Findings").is_none());
    t.click_side("Clear");
    t.settle(3);
    assert!(t.side_text("Start Investigation").is_some());
}

/// The Legend and Find pages in several states.
#[test]
#[ignore]
fn side_page_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                let shot = |t: &mut T, name: &str| {
                    t.settle(8);
                    let r = Rect::from_min_size(Pos2::ZERO, t.screen);
                    t.picture(r, &format!("pg_{}_{pt}_{name}", if dark { "dark" } else { "light" }));
                };
                let keys = t.app.doc().unwrap().trace.tasks.clone();
                t.app.right_tab = RightTab::Legend;
                shot(&mut t, "legend");
                t.app.doc_mut().unwrap().legend_filter = "cs".into();
                shot(&mut t, "legend_f");
                t.app.doc_mut().unwrap().toggle_task(&keys[3]);
                shot(&mut t, "legend_sel");
                t.app.doc_mut().unwrap().legend_filter = "zzzz".into();
                shot(&mut t, "legend_none");
                let d = t.app.doc_mut().unwrap();
                d.legend_filter.clear();
                d.set_heatmap_filter(keys[2..9].iter().cloned().collect(), "Core_0 → Core_1");
                shot(&mut t, "legend_heat");
                t.app.clear_timeline_filter();
                t.app.right_tab = RightTab::Find;
                shot(&mut t, "find");
                for (q, name) in [("cs", "find_q"), ("cs", "find_n"), ("zzzz", "find_none"), ("", "find_m")] {
                    let d = t.app.doc_mut().unwrap();
                    d.find_query = q.into();
                    d.find_mode = if name == "find_m" { 3 } else { 0 };
                    crate::panels::recompute_find(d);
                    if name == "find_n" {
                        crate::panels::find_step(d, true);
                    }
                    shot(&mut t, name);
                }
            });
        }
    });
}

/// The Marks page: empty, with cursors and marks, and with its cards closed.
#[test]
#[ignore]
fn marks_page_states() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.right_tab = RightTab::Marks;
                for name in ["marks0", "marks", "marks_shut"] {
                    let d = t.app.doc_mut().unwrap();
                    let (a, b) = (d.trace.time_min, d.trace.time_max);
                    let at = |f: f64| a + ((b - a) as f64 * f) as i64;
                    if name == "marks" {
                        d.cursors = vec![at(0.30), at(0.55), at(0.42)];
                        for f in [0.2, 0.7] {
                            d.add_mark(at(f), true, 3);
                        }
                        d.add_mark(at(0.5), false, 3);
                        d.annotations[0].label = "late here".into();
                    }
                    if name == "marks_shut" {
                        t.app.panels.marks.shut_all();
                    }
                    t.settle(8);
                    let r = Rect::from_min_size(Pos2::ZERO, t.screen);
                    t.picture(r, &format!("pg_{}_{pt}_{name}", if dark { "dark" } else { "light" }));
                }
            });
        }
    });
}

/// The AI page before the first question, and with an issue above it.
#[test]
#[ignore]
fn ai_page_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.right_tab = RightTab::Ai;
                for name in ["ai", "ai_issue", "ai_text"] {
                    t.settle(3);
                    let s = t.app.ai.session.as_mut().unwrap();
                    s.evidence.payload = (name == "ai_issue").then(|| {
                        serde_json::json!({
                            "finding": {"title": "Core load imbalance", "task": "CS[53]"},
                            "evidence_quality": {"band": "well-supported"},
                            "interpreted": {"scope": "full trace"},
                        })
                    });
                    if name == "ai_text" {
                        s.input = "Why is CS[53] late?\nSecond line, which is long enough to be broken at the end of the box.".into();
                    }
                    t.settle(8);
                    let r = Rect::from_min_size(Pos2::ZERO, t.screen);
                    t.picture(r, &format!("pg_{}_{pt}_{name}", if dark { "dark" } else { "light" }));
                }
            });
        }
    });
}

/// The rows' scroll bar goes on beside the CPU graph and works there, too.
#[test]
fn the_row_bar_goes_down_beside_the_cpu_graph() {
    let mut t = T::new(1);
    assert!(t.app.show_cpu_load);
    let timeline = t.app.tl_capture.unwrap();
    let x = timeline.right() + 7.0;
    let rows = |t: &T| t.app.doc().unwrap().scroll_y;
    assert_eq!(rows(&t), 0.0);
    // Its handle starts at the first row, under the time ruler.
    t.drag(Pos2::new(x, timeline.top() + 60.0), Vec2::new(0.0, 2000.0));
    let end = rows(&t);
    assert!(end > 100.0, "{end}");
    // Now it is at the end, beside the graph.
    let low = Pos2::new(x, t.app.tl_capture.unwrap().bottom() + 30.0);
    t.drag(low, Vec2::new(0.0, -40.0));
    assert!(rows(&t) < end - 20.0 && rows(&t) > 0.0, "{} of {end}", rows(&t));
}

/// The wheel zooms with Ctrl, also on a Mac, where ⌘ does it.
#[test]
fn ctrl_and_the_wheel_zoom_the_timeline() {
    let mut t = T::new(1);
    let mac_ctrl = Modifiers { ctrl: true, ..Default::default() };
    let mac_cmd = Modifiers { mac_cmd: true, command: true, ..Default::default() };
    for (held, zooms) in [(mac_ctrl, true), (mac_cmd, true), (Modifiers::NONE, false)] {
        let before = t.app.doc().unwrap().tpp;
        t.wheel(Pos2::new(500.0, 300.0), Vec2::new(0.0, 60.0), held);
        t.settle(6);
        assert_eq!(t.app.doc().unwrap().tpp < before * 0.95, zooms, "{held:?}");
    }
}

/// A trace of one core can't be asked about its cores.
#[test]
fn one_core_is_said_on_the_ai_page() {
    const NOTE: &str = "This trace has a single core — not applicable.";
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Ai;
    t.app.open_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example.btf.gz").into());
    for _ in 0..2000 {
        t.run(vec![]);
        if t.app.tabs.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    for (tab, one) in [(1, true), (0, false)] {
        t.app.active = tab;
        t.app.right_tab = RightTab::Ai;
        t.settle(4);
        let d = t.app.doc().unwrap();
        assert_eq!(d.trace.core_names.len() == 1, one, "{}: {:?}", d.trace.path, d.trace.core_names);
        assert_eq!(t.side_text(NOTE).is_some(), one);
    }
}

/// The banner that says which Notebook the questions are about.
#[test]
fn the_notebook_banner_works() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Ai;
    t.settle(4);
    let long = format!("{}.btf", "a_long_trace_file_name_".repeat(6));
    let h = serde_json::json!({"investigation_title": "Why late?", "status_label": "Open", "trace": long, "scope": "C1–C2", "evidence_count": 3, "selected_count": 1, "stale_warning": "The trace changed"});
    t.app.ai.session.as_mut().unwrap().set_notebook_collab(Some(h), "**Scope** — C1–C2\n- one fact");
    t.settle(4);
    let right = t.screen.x - 40.0;
    let mut chips = vec![];
    for s in &t.drawn {
        let egui::Shape::Text(x) = s else { continue };
        let text = x.galley.text();
        if ["Open", "Scope: C1–C2", "3 evidence · 1 selected", "⚠ The trace changed"].contains(&text) || text.starts_with("a_long") {
            chips.push((text.to_string(), x.galley.rect.translate(x.pos.to_vec2())));
        }
    }
    assert_eq!(chips.len(), 5, "{chips:?}");
    assert!(chips[1].0.contains('…') && chips[1].0.ends_with(".btf"));
    for (i, (text, r)) in chips.iter().enumerate() {
        assert!(r.height() < 20.0 && r.right() < right, "{text}: {r:?}");
        assert!(chips[..i].iter().all(|(_, o)| !o.intersects(*r)), "{text} is over another one");
    }
    // What the AI gets can be opened and shut.
    assert!(t.side_text("one fact").is_none());
    for shown in [true, false] {
        t.click(t.part("What the AI receives").unwrap());
        t.settle(3);
        assert_eq!(t.side_text("one fact").is_some(), shown);
    }
    t.click_side("✕");
    t.settle(3);
    assert!(t.app.ai.session.as_ref().unwrap().nb_collab.is_none());
    assert!(t.side_text("COLLABORATING ON").is_none() && t.side_text("Why late?").is_none());
}

/// "More…" shows every question; what can't be asked now does nothing.
#[test]
fn the_more_menu_works() {
    let mut t = T::new(1);
    t.app.right_tab = RightTab::Ai;
    t.settle(4);
    t.click_text("More…");
    t.settle(3);
    for s in ["Start", "SMP", "What-if / Optimize", "Knowledge", "CPU Latency Investigation", "Save current finding…"] {
        let at = t.text(s).unwrap_or_else(|| panic!("{s}"));
        assert!(Rect::from_min_size(Pos2::ZERO, t.screen).contains(at), "{s} is at {at:?}");
    }
    // There is no second trace to compare with.
    let at = t.text("Trace Compare").unwrap();
    t.click(at);
    t.settle(3);
    assert!(!t.app.ai.busy() && t.text("Knowledge").is_some(), "the menu stays");
    // Its button shuts it, too.
    for open in [false, true] {
        t.click_text("More…");
        t.settle(3);
        assert_eq!(t.text("Knowledge").is_some(), open);
    }
    t.click_text("Save as template…");
    t.settle(3);
    assert!(t.text("Knowledge").is_none(), "it is shut");
    assert!(t.app.ai.asks_recipe_name());
    t.key(egui::Key::Escape);
    t.settle(3);

    // Without the AI there is no page to ask from.
    t.app.rc.set("ai", "enabled", "false");
    t.settle(3);
    assert!(t.text("More…").is_none());
}

/// Windows with fields or labels like the inspector's.
#[test]
#[ignore]
fn window_pictures() {
    for c in cases().into_iter().filter(|c| c.name == "Metrics plot" || c.name == "Analysis Findings") {
        let mut t = T::at_scale(1, 2.0);
        t.open(&c);
        t.settle(20);
        let r = t.ctx.memory(|m| m.area_rect(c.id)).unwrap();
        t.picture(r, &format!("win_{}", c.name.replace(' ', "_")));
    }
}

/// The fields and buttons of the Migration & Corridor Inspector.
#[test]
fn the_inspector_works() {
    let mut t = T::new(1);
    t.app.doc_mut().unwrap().zoom_fit();
    t.settle(3);
    t.app.open_inspector("heatmap");
    t.settle(20);
    let window = t.ctx.memory(|m| m.area_rect(Id::unique("corridor_inspector"))).unwrap();
    // The paths in the table, from the top; the heatmap has them too.
    let paths = |t: &T| {
        let mut all: Vec<(i32, String)> = vec![];
        for s in &t.drawn {
            let egui::Shape::Text(g) = s else { continue };
            let name = g.galley.text();
            if name.contains('→') && name.len() < 9 && g.pos.x < window.left() + 180.0 && g.pos.y > window.top() + 200.0 {
                all.push((g.pos.y as i32, name.to_string()));
            }
        }
        all.sort();
        all.into_iter().map(|p| p.1).collect::<Vec<_>>()
    };
    let all = paths(&t);
    assert_eq!((all.len(), all[0].as_str()), (12, "c2→c3"));

    // A drop-down: its list, and what is picked in it.
    t.click_text("All paths");
    t.click_text("Top 5");
    assert_eq!(paths(&t), all[..5]);
    assert!(!egui::Popup::is_any_open(&t.ctx));
    assert_eq!(t.text("All paths"), None);
    t.click_text("Top 5");
    t.click_text("All paths");
    assert_eq!(paths(&t), all);

    // Without cursors there is nothing to pick them for.
    t.click_text("Follow zoom");
    t.click_text("Cursor C1–Cn");
    assert!(egui::Popup::is_any_open(&t.ctx));
    t.key(Key::Escape);
    t.settle(3);

    // Nothing is selected: the buttons for it are off.
    t.click_text("Filter Inspector");
    assert!(t.text("Inspector filters: None").is_some());
    t.click_text("Path info");
    assert!(t.part("Select a core path to inspect").is_some());
    let row = t.drawn.iter().find_map(|s| match s {
        egui::Shape::Text(g) if g.galley.text() == "c1→c2" => Some(g.pos + Vec2::new(4.0, 4.0)),
        _ => None,
    });
    let row = row.unwrap();
    t.click(row);
    assert!(t.part("└── ").is_some(), "the tasks of the path");
    assert!(t.text("Core_1 → Core_2 selected").is_some());
    assert!(t.part("Migration volume:  518").is_some());
    t.click_text("Filter Inspector");
    assert!(t.text("Inspector filters: None").is_none());
    t.click_text("Clear Inspector filters");
    assert!(t.text("Inspector filters: None").is_some());

    // The arrow closes the path again.
    t.click(row - Vec2::new(14.0, 0.0));
    assert_eq!(paths(&t), all);

    // The order of the table.
    t.click_text("Core path");
    let mut sorted = all.clone();
    sorted.sort();
    assert_eq!(paths(&t), sorted);

    t.click_text("Close");
    assert!(!t.app.inspector.open);
}

/// With a large font, the page for a path is higher than its pane: it scrolls.
#[test]
fn the_page_of_a_path_scrolls() {
    let mut t = T::new(1);
    t.app.set_ui_font_pt(14.0);
    t.app.apply_theme(&t.ctx.clone());
    t.app.open_inspector("heatmap");
    let trace = t.app.doc().unwrap().trace.clone();
    t.app.inspector.test_select(&trace, 0, None);
    t.settle(20);
    let window = t.ctx.memory(|m| m.area_rect(Id::unique("corridor_inspector"))).unwrap();
    let top = t.part("selected").unwrap();
    t.wheel(top + Vec2::new(0.0, 60.0), Vec2::new(0.0, -2000.0), Modifiers::NONE);
    // Its last button is above the buttons of the window.
    let last = t.text("Ask AI").unwrap();
    assert!(last.y < window.bottom() - 60.0, "{last:?} {window:?}");
    t.click(last);
    assert!(t.app.ai.busy() || t.app.right_tab == crate::app::RightTab::Ai || !crate::ai_panel::ai_enabled());
}

/// The Migration & Corridor Inspector, with nothing and with a path selected.
#[test]
#[ignore]
fn inspector_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.doc_mut().unwrap().zoom_fit();
                t.settle(3);
                t.app.open_inspector("heatmap");
                t.settle(20);
                let r = t.ctx.memory(|m| m.area_rect(Id::unique("corridor_inspector"))).unwrap();
                // Its content, below the title bar.
                let r = Rect::from_min_max(Pos2::new(r.left() + 1.0, r.bottom() - 721.0), r.max - Vec2::splat(1.0));
                println!("inspector {r:?}");
                let name = |n: &str| format!("ci_{}_{pt}_{n}", if dark { "dark" } else { "light" });
                t.picture(r, &name("heat"));
                let trace = t.app.doc().unwrap().trace.clone();
                t.app.inspector.test_select(&trace, 0, Some(3));
                t.settle(6);
                t.picture(r, &name("info"));
            });
        }
    });
}

/// The "More…" menu of the AI page, and the Notebook banner above the
/// conversation.
#[test]
#[ignore]
fn ai_menu_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.right_tab = RightTab::Ai;
                t.settle(6);
                let name = |n: &str| format!("pg_{}_{pt}_{n}", if dark { "dark" } else { "light" });
                let all = Rect::from_min_size(Pos2::ZERO, t.screen);
                for (n, stale, digest) in [("ai_nb", true, true), ("ai_nb2", true, true), ("ai_nb3", false, false)] {
                    let mut h = serde_json::json!({"investigation_title": "Why is CS[53] late?", "status_label": "In progress", "scope": "C1–C2", "evidence_count": 3});
                    if stale {
                        h["trace"] = "example-4cores.btf.gz".into();
                        h["selected_count"] = 1.into();
                        h["stale_warning"] = "The trace changed".into();
                    }
                    let text = if digest { "**Question** Why is CS[53] late?\n\n- one fact\n- another fact" } else { "" };
                    t.app.ai.session.as_mut().unwrap().set_notebook_collab(Some(h), text);
                    t.settle(4);
                    if n == "ai_nb2" {
                        t.click(t.part("What the AI receives").unwrap());
                        t.settle(3);
                    }
                    t.run(vec![Event::PointerMoved(Pos2::new(600.0, 5.0))]);
                    t.settle(8);
                    t.picture(all, &name(n));
                }
                t.app.ai.session.as_mut().unwrap().set_notebook_collab(None, "");
                t.settle(4);
                t.click_side("More…");
                t.run(vec![Event::PointerMoved(Pos2::new(600.0, 5.0))]);
                t.settle(30);
                t.picture(all, &name("ai_more"));
            });
        }
    });
}

/// The Statistics page with the guide, a search, a hidden kind of sections
/// and a scope.
#[test]
#[ignore]
fn statistics_state_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.app.doc_mut().unwrap().fit_mode = true;
                t.screen = Vec2::new(1500.0, 950.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.right_tab = RightTab::Stats;
                t.settle(8);
                let shot = |t: &mut T, name: &str| {
                    t.settle(8);
                    let r = Rect::from_min_size(Pos2::ZERO, t.screen);
                    t.picture(r, &format!("pg_{}_{pt}_{name}", if dark { "dark" } else { "light" }));
                };
                t.app.stats.guide_open = true;
                shot(&mut t, "guide");
                t.app.stats.guide_open = false;
                t.settle(2);
                t.click(t.side_text("Find section…").unwrap());
                t.run(vec![Event::Text("mi".into())]);
                shot(&mut t, "sfind");
                t.key(Key::Escape);
                t.settle(3);
                t.click(t.texts().iter().find(|s| s.starts_with("Triage  ")).map(|s| s.to_string()).and_then(|s| t.side_text(&s)).unwrap());
                t.run(vec![Event::PointerMoved(Pos2::new(600.0, 5.0))]);
                shot(&mut t, "hidden");
                t.click_side("Show all");
                let d = t.app.doc_mut().unwrap();
                let (a, b) = (d.trace.time_min, d.trace.time_max);
                d.cursors = [0.2, 0.6].map(|f| a + ((b - a) as f64 * f) as i64).into();
                d.core_filter = [d.trace.core_names[0].clone()].into();
                t.app.stats.collapsed.insert("task_health".into(), false);
                t.run(vec![Event::PointerMoved(Pos2::new(600.0, 5.0))]);
                shot(&mut t, "scope");
            });
        }
    });
}

/// Every section of the Statistics page, opened, in one tall picture.
#[test]
#[ignore]
fn statistics_section_pictures() {
    std::thread::scope(|s| {
        for (pt, dark) in [(8.0, true), (8.0, false), (12.0, true)] {
            s.spawn(move || {
                let mut t = T::at_scale(1, 2.0);
                t.app.set_ui_font_pt(pt);
                t.app.apply_theme(&t.ctx.clone());
                if t.app.dark != dark {
                    let ctx = t.ctx.clone();
                    t.app.toggle_theme(&ctx);
                }
                t.app.right_tab = RightTab::Stats;
                for id in crate::stats_catalog::SECTIONS {
                    t.app.stats.collapsed.insert(id.to_string(), false);
                }
                // As wide as with the scroll bar that this page does not need.
                t.app.force_right_w = Some(440.0);
                t.screen = Vec2::new(1500.0, 12_000.0);
                t.settle(8);
                let r = Rect::from_min_max(Pos2::new(1050.0, 0.0), t.screen.to_pos2());
                let name = format!("secs_{}_{pt}", if dark { "dark" } else { "light" });
                t.picture(r, &name);
                // The texts with their places, to compare with the Python app.
                if let Ok(dir) = std::env::var("BTF_VIEWER_PICTURES") {
                    let line = |s: &egui::Shape| match s {
                        egui::Shape::Text(g) => Some(format!("{:.1}\t{:.1}\t{}\n", g.pos.x, g.pos.y + g.galley.rect.top(), g.galley.text().replace('\n', " "))),
                        _ => None,
                    };
                    std::fs::write(format!("{dir}/{name}.txt"), t.drawn.iter().filter_map(line).collect::<String>()).unwrap();
                }
            });
        }
    });
}

/// The spin box beside `label` in the settings: its place.
fn spin_box(t: &T, label: &str) -> Rect {
    let at = t.drawn.iter().find_map(|s| match s {
        egui::Shape::Text(g) if g.galley.text() == label => Some(g.galley.rect.translate(g.pos.to_vec2())),
        _ => None,
    });
    let l = at.unwrap_or_else(|| panic!("{label:?} is not on screen"));
    let top = (l.center().y - 11.0).round();
    Rect::from_min_size(Pos2::new((l.right() + 16.0).round(), top), Vec2::new(110.0, 32.0))
}

fn settings(t: &mut T, page: &str) {
    t.app.open_settings_at(page);
    t.settle(6);
}

/// The buttons, the keys, the wheel and typing change a value, within its
/// limits, and it shows at once.
#[test]
fn settings_spin_boxes() {
    let mut t = T::new(1);
    settings(&mut t, "Layout");
    let r = spin_box(&t, "Row height:");
    let (up, down) = (r.right_top() + Vec2::new(-10.0, 9.0), r.right_bottom() + Vec2::new(-10.0, -9.0));
    t.click(up);
    t.click(up);
    t.click(down);
    assert_eq!(t.app.cfg.row_h, 23.0);
    // It has the keyboard now, with all digits selected.
    t.key(Key::ArrowUp);
    t.key(Key::PageUp);
    assert_eq!(t.app.cfg.row_h, 34.0);
    t.run(vec![Event::Text("4".into())]);
    t.settle(1);
    assert_eq!(t.app.cfg.row_h, 34.0, "4 is below the least height");
    t.run(vec![Event::Text("7".into())]);
    t.settle(1);
    assert_eq!(t.app.cfg.row_h, 47.0);
    // Neither a letter nor a third digit gets in.
    for s in ["x", "1", "."] {
        t.run(vec![Event::Text(s.into())]);
        t.settle(1);
    }
    assert!(t.app.cfg.row_h == 47.0 && t.text("47").is_some());
    t.wheel(r.center(), Vec2::new(0.0, 120.0), Modifiers::NONE);
    assert_eq!(t.app.cfg.row_h, 49.0);
    t.wheel(r.center(), Vec2::new(0.0, 6000.0), Modifiers::NONE);
    assert_eq!(t.app.cfg.row_h, 60.0);
    // Held down, a button repeats after half a second.
    t.button(down, true, PointerButton::Primary);
    t.settle(20);
    assert_eq!(t.app.cfg.row_h, 59.0);
    t.settle(40);
    assert!(t.app.cfg.row_h <= 56.0, "{}", t.app.cfg.row_h);
    t.button(down, false, PointerButton::Primary);
    let z = spin_box(&t, "1:1 zoom level:");
    t.click(z.right_top() + Vec2::new(-10.0, 9.0));
    assert_eq!(t.app.cfg.tpp_ns, 2.5);
    assert!(t.text("2.5").is_some() && t.text(" ns/px").is_some());
    // Enter in a box is OK.
    t.key(Key::Enter);
    assert!(t.app.settings_ui.is_none());
    assert_eq!(t.app.rc.get("view", "timescale_per_px_default"), "2.5");
}

/// Everything on the pages, OK keeps it and a new start has it again.
#[test]
fn settings_are_kept() {
    let mut t = T::new(1);
    settings(&mut t, "Appearance");
    let up = |t: &mut T, label: &str| {
        let r = spin_box(t, label);
        t.click(r.right_top() + Vec2::new(-10.0, 9.0));
    };
    up(&mut t, "Timeline labels:");
    assert_eq!(t.app.cfg.font_px, 12.0);
    let wide = t.text("Reset to Defaults").unwrap();
    up(&mut t, "UI / menus:");
    t.settle(3);
    assert_eq!(t.app.ui_font_px(), 12.0);
    assert!(t.text("Reset to Defaults").unwrap().x > wide.x, "the dialog itself has the new size");
    t.click_text("Layout");
    for label in ["Label column:", "STI collapsed height:", "STI expanded height:"] {
        up(&mut t, label);
    }
    t.click_text("Display");
    t.click_text("Link A/B timeline zoom when switching compare tabs");
    t.click_text("Highlight segments on label hover");
    let now = |a: &BtfApp| (a.cfg.label_width, a.cfg.sti_row_h, a.cfg.sti_waveform_h, a.link_viewports, a.cfg.hover_highlight, a.cfg.font_px, a.ui_font_px());
    let want = (170.0, 19.0, 81.0, true, true, 12.0, 12.0);
    assert_eq!(now(&t.app), want);
    assert_eq!(t.app.doc().unwrap().label_width, 170.0);
    t.click_text("OK");
    assert!(t.app.settings_ui.is_none());
    assert_eq!(now(&T::new(1).app), want);
}

/// Cancel takes all of it back, a Reset with the Statistics layout too.
#[test]
fn settings_cancel_and_reset() {
    let mut t = T::new(1);
    t.app.cfg.label_width = 200.0;
    t.app.cfg.sti_row_h = 30.0;
    t.app.cfg.tpp_ns = 5.0;
    t.app.stats.pins = vec!["tasks".into()];
    t.app.stats.order.rotate_left(1);
    let state = |t: &T| {
        let (a, d) = (&t.app, t.app.doc().unwrap());
        (a.cfg.label_width, a.cfg.sti_row_h, a.cfg.tpp_ns, a.stats.pins.clone(), a.stats.order.clone(), a.ui_font_px(), d.label_width, d.tpp_ns)
    };
    t.settle(2);
    let was = state(&t);
    settings(&mut t, "Appearance");
    let r = spin_box(&t, "UI / menus:");
    t.click(r.right_top() + Vec2::new(-10.0, 9.0));
    t.click_text("Reset to Defaults");
    t.settle(2);
    let reset = state(&t);
    assert_eq!((reset.0, reset.1, reset.2, reset.5, reset.6, reset.7), (160.0, 18.0, 2.0, 11.0, 160.0, 2.0));
    assert_eq!((&reset.3[..], &reset.4[0][..]), (&["cores".to_string()][..], crate::stats_catalog::SECTIONS[0]));
    t.click_text("Cancel");
    t.settle(2);
    assert_eq!(state(&t), was);
    settings(&mut t, "Appearance");
    t.click_text("Reset to Defaults");
    t.click_text("OK");
    t.settle(2);
    assert_eq!(state(&t), reset);
}

/// The arrow keys go through the pages and change a combo box; its list
/// takes the arrow keys and Enter.
#[test]
fn settings_by_keyboard() {
    let mut t = T::new(1);
    settings(&mut t, "Appearance");
    t.key(Key::ArrowDown);
    t.key(Key::ArrowDown);
    t.settle(1);
    assert_eq!(t.app.settings_ui.as_ref().unwrap().page, 2);
    assert!(!t.app.cfg.sti_step);
    t.click_text("Linear (point to point)");
    t.key(Key::ArrowUp);
    t.key(Key::Enter);
    t.settle(2);
    assert!(t.app.cfg.sti_step && t.app.settings_ui.is_some());
    t.key(Key::ArrowDown);
    assert!(!t.app.cfg.sti_step, "without the list");
}

/// The label column has one width, for all tabs.
#[test]
fn label_width_is_shared() {
    let mut t = T::new(2);
    let r = t.app.tl_capture.unwrap();
    let w = t.app.doc().unwrap().label_width;
    t.drag(Pos2::new(r.left() + w, r.center().y), Vec2::new(40.0, 0.0));
    near(t.app.cfg.label_width.into(), f64::from(w) + 40.0, 0.5);
    t.app.switch_tab(1);
    t.settle(2);
    assert_eq!(t.app.doc().unwrap().label_width, t.app.cfg.label_width);
}

/// Link A/B: the other tab shows the same part of its trace, and only then.
#[test]
fn linked_zoom_follows_to_the_other_tab() {
    let mut t = T::new(2);
    let part = |t: &T| {
        let d = t.app.doc().unwrap();
        let (lo, hi) = d.visible_range();
        ((lo - d.trace.time_min as f64) / d.span(), (hi - d.trace.time_min as f64) / d.span())
    };
    let a = part(&t);
    assert!(a.1 - a.0 < 0.1);
    let name = t.app.tabs[1].doc.name.clone();
    t.click_text(&name);
    assert_eq!(t.app.active, 1);
    assert!(part(&t).1 - part(&t).0 > 0.9, "not linked");
    t.app.link_viewports = true;
    let first = t.app.tabs[0].doc.name.clone();
    t.app.switch_tab(0);
    t.settle(2);
    assert!(part(&t).1 - part(&t).0 > 0.9, "all of the other one was in view");
    t.app.doc_mut().unwrap().zoom_center(20.0);
    t.settle(2);
    let a = part(&t);
    t.command(Key::Tab);
    t.settle(2);
    let b = part(&t);
    assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
    // Only the user's own change of tab counts.
    t.app.doc_mut().unwrap().zoom_center(4.0);
    t.settle(1);
    t.app.close_tab(1);
    t.settle(2);
    assert_eq!(t.app.doc().unwrap().name, first);
    assert_eq!(part(&t), a);
}

/// Closing a tab in the background leaves the one in front.
#[test]
fn closing_another_tab_keeps_this_one() {
    let mut t = T::new(2);
    t.app.switch_tab(1);
    let id = t.app.doc().unwrap().id;
    t.app.close_tab(0);
    t.settle(1);
    assert_eq!(t.app.doc().unwrap().id, id);
}

/// The pointer on a task's label marks its rows, in both views and layouts,
/// if the setting is on.
#[test]
fn hovering_a_label_marks_the_rows() {
    let mut t = T::new(1);
    for (core, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
        let d = t.app.doc_mut().unwrap();
        d.core_view = core;
        d.set_vertical(vertical);
        d.scroll_y = 0.0;
        t.settle(3);
        let d = t.app.doc().unwrap();
        // A task in some row of the first ones.
        let r = t.app.tl_capture.unwrap();
        let ruler = d.ruler();
        let mut marks = vec![];
        for on in [false, true] {
            t.app.cfg.hover_highlight = on;
            let mut n = 0;
            for i in 0..8 {
                let along = ruler + 12.0 + 26.0 * i as f32;
                let at = if vertical { Vec2::new(along, 20.0) } else { Vec2::new(20.0, along) };
                t.run(vec![Event::PointerMoved(r.min + at)]);
                t.settle(1);
                n += t.drawn.iter().filter(|s| matches!(s, egui::Shape::Rect(b) if b.fill.a() == 35)).count();
            }
            marks.push(n);
        }
        assert_eq!(marks[0], 0, "core {core}, vertical {vertical}");
        assert!(marks[1] >= 5, "core {core}, vertical {vertical}: {marks:?}");
    }
    t.app.cfg.hover_highlight = true;
}

/// xorshift: the same clicks for the same seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn one<X: Copy>(&mut self, of: &[X]) -> X {
        of[self.below(of.len())]
    }
}

/// Random clicks, keys, wheels and windows: nothing may panic, and the view
/// stays inside the trace.
fn monkey(seed: u64, steps: usize) {
    use btf_core::snapshot::Image;
    let mut d = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let mut t = T::with_demo(1 + d.below(2), 0.0);
    t.app.rc.set("ai", "enabled", "True");
    let out = TempFile::new(&format!("monkey-{seed}"));
    let windows: Vec<Case> = cases().into_iter().chain(boxes()).collect();
    const KEYS: &[Key] = &[
        Key::A, Key::B, Key::C, Key::E, Key::F, Key::G, Key::I, Key::J, Key::K, Key::L, Key::M, Key::N, Key::O, Key::P, Key::R, Key::S, Key::T, Key::V, Key::W, Key::X, Key::Y, Key::Z,
        Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Plus, Key::Minus, Key::Equals, Key::Slash, Key::Comma, Key::Escape, Key::Escape, Key::Enter, Key::Tab, Key::Space, Key::Delete, Key::Backspace,
        Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::F1, Key::F3, Key::F11,
    ];
    const MODS: &[Modifiers] = &[Modifiers::NONE, Modifiers::NONE, Modifiers::NONE, Modifiers::COMMAND, Modifiers::SHIFT, Modifiers::ALT];
    const WORDS: &[&str] = &["a", "12", "-1", "1e999", "nan", "Task", "é🙂", "%zz", "*", "[(", "\\", "0", "99999999999999999999", " ", "3 ms", "開始"];
    let mut last = Pos2::new(600.0, 400.0);
    for step in 0..steps {
        crate::outside::SAVE_AS.set(Some(out.0.clone()));
        let at = match d.below(8) {
            0 | 1 => last,
            2 | 3 => {
                // Something with text on it.
                let texts: Vec<Pos2> = t.drawn.iter().filter_map(|s| if let egui::Shape::Text(x) = s { Some(x.galley.rect.translate(x.pos.to_vec2()).center()) } else { None }).collect();
                if texts.is_empty() { last } else { texts[d.below(texts.len())] }
            }
            _ => Pos2::new(d.below(t.screen.x as usize + 1) as f32, d.below(t.screen.y as usize + 1) as f32),
        };
        let what = if step == 0 && seed % 2 == 0 { 95 } else { d.below(100) };
        if std::env::var("BTF_VIEWER_MONKEY_LOG").is_ok() {
            eprintln!("{seed}/{step}: {what} at {at:?}");
        }
        match what {
            0..=39 => t.click(at),
            40..=49 => {
                let b = d.one(&[PointerButton::Secondary, PointerButton::Secondary, PointerButton::Middle]);
                t.button(at, true, b);
                t.button(at, false, b);
                t.settle(2);
            }
            50..=53 => {
                t.click(at);
                t.click(at);
            }
            54..=63 => {
                let by = Vec2::new(d.below(500) as f32 - 250.0, d.below(400) as f32 - 200.0);
                t.drag(at, by);
            }
            64..=71 => {
                let delta = d.one(&[Vec2::new(0.0, 120.0), Vec2::new(0.0, -120.0), Vec2::new(90.0, 0.0), Vec2::new(0.0, 5000.0), Vec2::new(0.0, -5000.0)]);
                let m = d.one(MODS);
                t.wheel(at, delta, m);
            }
            72..=76 => {
                // Keys while the button is down.
                t.button(at, true, PointerButton::Primary);
                for _ in 0..1 + d.below(4) {
                    let to = at + Vec2::new(d.below(300) as f32 - 150.0, d.below(200) as f32 - 100.0);
                    t.run(vec![Event::PointerMoved(to)]);
                    let key = d.one(&[Key::Delete, Key::Delete, Key::Backspace, Key::Z, Key::Z, Key::Y, Key::Escape, Key::W, Key::C, Key::Tab, Key::Num1, Key::F, Key::V]);
                    let modifiers = d.one(&[Modifiers::NONE, Modifiers::COMMAND]);
                    t.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
                    t.run(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
                    t.run(vec![Event::PointerMoved(to + Vec2::new(9.0, 7.0))]);
                }
                t.button(at, false, PointerButton::Primary);
                t.settle(2);
            }
            77..=84 => {
                let (key, modifiers) = (d.one(KEYS), d.one(MODS));
                t.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
                t.run(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
            }
            85..=90 => t.run(vec![Event::Text(d.one(WORDS).into())]),
            91..=94 if t.app.doc().is_some() && t.app.tabs.len() < 4 => {
                let c = &windows[d.below(windows.len())];
                if !c.name.starts_with("Snapshot") || t.app.snap.is_none() {
                    (c.open)(&mut t);
                }
                t.settle(4);
            }
            95 => {
                t.screen = Vec2::new(200.0 + d.below(1700) as f32, 150.0 + d.below(1000) as f32);
                let cfg = &mut t.app.cfg;
                cfg.label_width = 60.0 + d.below(541) as f32;
                cfg.time_decimals = d.below(10);
                cfg.font_pt = 6.0 + d.below(19) as f32;
                cfg.font_px = crate::app::font_px(cfg.font_pt);
                cfg.row_h = 12.0 + d.below(49) as f32;
                cfg.cpu_row_h = 16.0 + d.below(105) as f32;
                cfg.sti_waveform_h = 40.0 + d.below(261) as f32;
                let (width, vertical) = (cfg.label_width, d.below(2) == 0);
                for x in &mut t.app.tabs {
                    x.doc.label_width = width;
                }
                t.app.set_vertical(vertical);
                t.settle(2);
            }
            96 => {
                let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata");
                let name = d.one(&["example-4cores.btf.gz", "example-2cores.btf.gz", "nothing.btf"]);
                if t.app.tabs.len() < 3 {
                    t.app.open_file(format!("{dir}/{name}"));
                }
                for _ in 0..200 {
                    t.run(vec![]);
                    if t.app.loading.is_none() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            97 if t.app.snap.is_none() => {
                let (w, h) = d.one(&[(1u32, 1u32), (900, 600), (3, 700)]);
                t.app.snap = Some(crate::snapshot_editor::SnapshotEditor::new(Image { w, h, px: vec![200; (w * h * 4) as usize] }, 1.0, t.screen));
                t.settle(3);
            }
            _ => t.settle(5),
        }
        last = at;
        for x in &t.app.tabs {
            let v = &x.doc;
            let (lo, hi) = (v.trace.time_min as f64, v.trace.time_max as f64);
            assert!(v.tpp.is_finite() && v.tpp > 0.0 && v.t0 >= lo - 1.0 && v.t0 <= hi + 1.0 && v.scroll_y.is_finite(), "seed {seed}, step {step}: tpp {} t0 {} in {lo}..{hi}, scroll {}", v.tpp, v.t0, v.scroll_y);
        }
        assert!(t.app.tabs.is_empty() || t.app.active < t.app.tabs.len(), "seed {seed}, step {step}: no active tab");
    }
}

#[test]
fn monkey_for_a_while() {
    monkey(7, 60);
}

/// Nothing to do: the window is not drawn again and again.
#[test]
fn an_idle_window_rests() {
    let mut t = T::new(1);
    // The overview map goes after two seconds.
    t.settle(200);
    assert!(t.rest > Duration::from_secs(60), "drawn again after {:?}", t.rest);
    t.app.status("Saved", 4000);
    t.run(vec![]);
    assert!(t.rest <= Duration::from_secs(4) && t.rest > Duration::from_secs(1), "the message goes by itself: {:?}", t.rest);
}

/// A tool of the model can open another page: the talk goes on all the same.
#[test]
fn ai_answers_arrive_on_any_page() {
    let mut t = T::new(1);
    t.app.rc.set("ai", "enabled", "True");
    t.app.right_tab = RightTab::Stats;
    let answer = btf_core::ai::client::ChatTurn { content: "Task A is late.".into(), ..Default::default() };
    crate::ai_panel::test_ask(&mut t.app, "why?", vec![Ok(answer)]);
    for _ in 0..200 {
        t.run(vec![]);
        if !t.app.ai.busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!t.app.ai.busy(), "the answer waits");
    assert!(t.app.right_tab == RightTab::Stats);
}

/// Undo, redo, start and end belong to the text field that has the focus.
#[test]
fn undo_while_typing_is_for_the_text() {
    let mut t = T::new(1);
    let d = t.app.doc_mut().unwrap();
    let at = d.trace.time_min + 1000;
    d.add_cursor(at, 4);
    let main = t.main();
    t.app.focus_find();
    t.settle(5);
    t.run(vec![Event::Text("abc".into())]);
    assert_eq!(t.app.doc().unwrap().find_query, "abc", "the field has the focus");
    for key in [Key::Z, Key::Y, Key::Home, Key::End] {
        t.command(key);
    }
    let now = t.main();
    assert_eq!((now.cursors, now.t0), (main.cursors, main.t0));
    t.ctx.memory_mut(|m| m.stop_text_input());
    t.settle(1);
    t.command(Key::Z);
    assert!(t.main().cursors.is_empty(), "with no field, it is for the timeline");
}

#[test]
fn close_all_tabs_keeps_their_views() {
    let mut t = T::new(2);
    let path = t.app.tabs[0].doc.path.clone();
    let d = t.app.doc_mut().unwrap();
    let at = d.trace.time_min + 1000;
    d.add_cursor(at, 4);
    t.app.close_all_tabs();
    t.settle(2);
    t.app.open_file(path);
    t.wait_loaded();
    assert_eq!(t.main().cursors, [at]);
}

impl T {
    fn wait_loaded(&mut self) {
        for _ in 0..2000 {
            self.run(vec![]);
            if self.app.loading.is_none() && self.app.queue.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("still loading");
    }
}

/// Twice while it loads, and twice while it waits: one tab each.
#[test]
fn a_trace_opened_twice_gets_one_tab() {
    let mut t = T::fresh();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata");
    let files = [format!("{dir}/example-4cores.btf.gz"), format!("{dir}/example-2cores.btf.gz")];
    for f in [&files[0], &files[0], &files[1], &files[1]] {
        t.app.open_file(f.clone());
        t.run(vec![]);
    }
    t.wait_loaded();
    assert_eq!(t.app.tabs.len(), 2);
}

/// Opening that trace later is not opening the tour again.
#[test]
fn a_cancelled_trace_takes_its_demo_with_it() {
    let mut t = T::fresh();
    let trace = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tracedata/example-2cores.btf.gz");
    t.app.demo_queue("<demo/>".into(), trace.into(), None);
    t.run(vec![]);
    assert!(t.app.loading.is_some() && t.app.demo_is_pending());
    t.app.cancel_loading();
    assert!(!t.app.demo_is_pending());
}

/// A lower limit takes the oldest cursors away, with OK but not with Cancel.
#[test]
fn fewer_cursors_allowed_are_fewer_cursors() {
    let mut t = T::new(1);
    t.app.cfg.max_cursors = 8;
    let start = t.app.doc().unwrap().trace.time_min;
    let all: Vec<i64> = (1..=7).map(|i| start + i * 1000).collect();
    t.app.doc_mut().unwrap().cursors = all.clone();
    for (button, left) in [("Cancel", &all[..]), ("OK", &all[3..])] {
        t.app.open_settings_at("Display");
        t.settle(6);
        t.app.cfg.max_cursors = 4;
        t.settle(2);
        t.click_text(button);
        t.settle(3);
        assert_eq!(t.main().cursors, left, "{button}");
    }
    t.app.doc_mut().unwrap().cursors = all;
    t.app.doc_mut().unwrap().add_cursor(start, 4);
    assert_eq!(t.main().cursors.len(), 4);
}

/// The tips of the Settings window, wherever the pointer rests.
#[test]
#[ignore = "takes long"]
fn settings_tips_everywhere() {
    for size in [SCREEN, Vec2::new(420.0, 320.0), Vec2::new(200.0, 150.0)] {
        for (page, _) in crate::settings_dialog::PAGES {
            let mut t = T::new(1);
            t.screen = size;
            t.app.open_settings_at(page);
            t.settle(6);
            for y in (4..size.y as i32).step_by(14) {
                for x in (4..size.x as i32).step_by(60) {
                    t.run(vec![Event::PointerMoved(Pos2::new(x as f32, y as f32))]);
                    t.time += 1.0;
                    t.settle(3);
                }
            }
        }
    }
}

/// The time at the pointer has less room than its text.
#[test]
fn hovering_a_very_narrow_timeline() {
    for vertical in [false, true] {
        let mut t = T::new(1);
        t.app.cfg.time_decimals = 9;
        t.app.cfg.label_width = 600.0;
        let d = t.app.doc_mut().unwrap();
        d.label_width = 600.0;
        d.set_vertical(vertical);
        for w in (0..24).map(|i| 300.0 + i as f32 * 40.0) {
            t.screen = Vec2::new(w, w);
            t.settle(3);
            for i in 1..40 {
                let p = i as f32 / 40.0 * w;
                t.run(vec![Event::PointerMoved(if vertical { Pos2::new(w * 0.4, p) } else { Pos2::new(p, w * 0.4) })]);
            }
        }
    }
}

/// Quitting while the last session is still being opened keeps all of it.
#[test]
fn quitting_early_keeps_the_session() {
    let mut t = T::new(2);
    t.app.switch_tab(1);
    let session = |rc: &crate::settings::Rc| (rc.get("files", "open_tabs_json"), rc.get("files", "active_tab_index"));
    eframe::App::on_exit(&mut t.app, None);
    let all = session(&t.app.rc);
    let mut u = T::fresh();
    u.run(vec![]);
    assert!(u.app.tabs.is_empty(), "nothing is loaded in the first frame");
    eframe::App::on_exit(&mut u.app, None);
    assert_eq!(session(&u.app.rc), all);
    u.wait_loaded();
    assert_eq!((u.app.tabs.len(), u.app.active), (2, 1));
    assert!(u.app.restoring.is_empty());
}

/// The view kept when the inspector was opened is of one trace only.
#[test]
fn a_kept_view_stays_with_its_trace() {
    let mut t = T::new(2);
    t.app.open_inspector("heatmap");
    t.settle(3);
    t.app.switch_tab(1);
    t.settle(3);
    let d = t.app.doc_mut().unwrap();
    let at = d.trace.time_min + 1000;
    d.add_cursor(at, 4);
    t.app.clear_timeline_filter();
    assert_eq!(t.main().cursors, [at]);
}

/// Something else in some places of saved data.
fn damage(v: &mut serde_json::Value, d: &mut Dice, one_in: usize) {
    use serde_json::{json, Value};
    if d.below(one_in) == 0 {
        let long = "9".repeat(40);
        let odd = [json!(null), json!("nan"), json!(1e308), json!(-1), json!(i64::MAX), json!(i64::MIN), json!(u64::MAX), json!(""), json!([]), json!({}), json!(true), json!("é中🗑`["), json!(0), json!(0.5), json!(long), json!(["", null, 3])];
        *v = odd[d.below(odd.len())].clone();
        return;
    }
    match v {
        Value::Array(a) => a.iter_mut().for_each(|x| damage(x, d, one_in)),
        Value::Object(m) => {
            for k in m.keys().cloned().collect::<Vec<_>>() {
                if d.below(one_in) == 0 {
                    m.remove(&k);
                } else {
                    damage(&mut m[&k], d, one_in);
                }
            }
        }
        _ => {}
    }
}

/// Saved views, notebooks and talks that were damaged can still be opened.
fn open_damaged(seed: u64, rounds: usize) {
    use serde_json::{json, Value};
    let mut dice = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let mut t = T::new(1);
    t.app.rc.set("ai", "enabled", "True");
    let d = t.app.doc_mut().unwrap();
    let start = d.trace.time_min;
    for i in 1..4 {
        d.add_cursor(start + i * 5000, 4);
        d.add_mark(start + i * 7000, i % 2 == 0, 3);
    }
    let view = t.app.view_payload();
    let evidence = json!({"source": "Statistics", "kind": "measured", "value": 5.0, "unit": "ms", "task": "A", "core": "Core_0", "scope": {"start": start, "end": start + 9000}});
    let refs = json!([{"kind": "metric", "label": "m", "metric": "Blocking"}, {"kind": "evidence", "range": {"start": start, "end": start + 5}, "time": start}]);
    let marks: Vec<Value> = ["observation", "hypothesis", "supporting", "contradicting", "verification"].iter().enumerate().map(|(i, k)| json!({"id": format!("b{i}"), "type": k, "title": "T é", "note": "n", "refs": refs, "seq": i, "evidence": evidence})).collect();
    let notebook = json!({"schema": "btf-viewer-investigation/2", "title": "N", "trace_identity": {"file": "a.btf", "time_scale": "ns", "span": {"start": 0, "end": 9}}, "analysis_range": {"start": start, "end": start + 90000}, "bookmarks": marks, "links": [{"from": "b2", "to": "b1", "kind": "supports"}], "conclusion": "c", "unresolved_questions": ["q", "r"], "status": "open", "updated_at": "2026-01-01T00:00:00", "next_seq": 9});
    let talk = json!({"payload": {"a": 1}, "plan": {"steps": [{"title": "x", "status": "done"}]}, "messages": [{"role": "user", "content": "why?"}, {"role": "assistant", "content": "# A\n|a|b|\n|-|-|\n|1|2|\n```mermaid\ngraph TD\nA-->B\n```", "tools": [{"name": "query_raw_events", "args": {"task": "A"}, "status": "ok", "summary": "3 rows"}], "turn_complete": true, "analysis_elapsed_s": 3.5}]});
    let kept = |t: &mut T, section: &str| {
        t.app.remember_tabs();
        t.app.rc.section(section).into_iter().next()
    };
    let saved: Vec<Option<(String, String)>> = ["trace_state", "tab_view"].iter().map(|s| kept(&mut t, s)).collect();
    for round in 0..rounds {
        let one_in = [4, 12, 40][dice.below(3)];
        let mut now = |v: &Value| {
            let mut v = v.clone();
            damage(&mut v, &mut dice, one_in);
            v
        };
        let (v, n, a) = (now(&view), now(&notebook), now(&talk));
        if std::env::var("BTF_VIEWER_MONKEY_LOG").is_ok() {
            eprintln!("{seed}/{round}: {v}\n{n}\n{a}");
        }
        t.app.apply_view_payload(&v);
        crate::ai_panel::restore_ai_case(&mut t.app, &a);
        t.app.right_tab = if round % 2 == 0 { RightTab::Ai } else { RightTab::Marks };
        t.settle(3);
        t.app.doc_mut().unwrap().investigation = Some(btf_core::notebook::load_investigation(&n));
        t.app.open_investigation_notebook();
        t.settle(3);
        let at = Pos2::new(t.screen.x * 0.3, t.screen.y * 0.4);
        t.click(at);
        t.wheel(at, Vec2::new(0.0, -300.0), Modifiers::NONE);
        t.app.nb.dlg = None;
        let _ = t.app.view_payload();
        for (section, old) in ["trace_state", "tab_view"].iter().zip(&saved) {
            if let Some((key, text)) = old {
                let v = now(&serde_json::from_str(text).unwrap());
                t.app.rc.set(section, key, &v.to_string());
                let d = &mut t.app.tabs[0].doc;
                crate::trace_memory::recall(d, &mut t.app.rc, 4);
            }
        }
        t.settle(3);
        let v = t.app.doc().unwrap();
        assert!(v.tpp.is_finite() && v.tpp > 0.0 && v.t0.is_finite() && v.scroll_y.is_finite(), "seed {seed}, round {round}: {} {}", v.tpp, v.t0);
    }
}

#[test]
fn damaged_saves_can_be_opened() {
    open_damaged(3, 12);
}

/// `BTF_VIEWER_MONKEY=first,count,rounds`
#[test]
#[ignore = "takes long"]
fn damaged_saves_for_long() {
    let v = std::env::var("BTF_VIEWER_MONKEY").unwrap_or("1,4,100".into());
    let v: Vec<u64> = v.split(',').map(|x| x.parse().unwrap()).collect();
    let bad: Vec<u64> = (v[0]..v[0] + v[1]).filter(|s| std::panic::catch_unwind(|| open_damaged(*s, v[2] as usize)).is_err()).collect();
    assert!(bad.is_empty(), "seeds that failed: {bad:?}");
}

/// `BTF_VIEWER_MONKEY=first,count,steps`
#[test]
#[ignore = "takes long"]
fn monkey_for_long() {
    let v = std::env::var("BTF_VIEWER_MONKEY").unwrap_or("1,4,300".into());
    let v: Vec<u64> = v.split(',').map(|x| x.parse().unwrap()).collect();
    let mut bad = vec![];
    for seed in v[0]..v[0] + v[1] {
        if std::panic::catch_unwind(|| monkey(seed, v[2] as usize)).is_err() {
            bad.push(seed);
        }
    }
    assert!(bad.is_empty(), "seeds that failed: {bad:?}");
}
