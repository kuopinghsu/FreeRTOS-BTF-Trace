//! The About and "Keyboard & Mouse Shortcuts" windows (`_AboutDialog`,
//! `_on_keyboard_shortcuts`).

use egui::{Align, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::compare_dialog::{qt_line_h, qt_text};
use crate::notebook_dialog::{adv, bld, btn_w, chevron, qprimary_at, qt_scroll_bars, qt_scroll_style, reg, semi, spaced_galley, text_at};
use crate::theme::{control_h, mix, readable_on, Tokens, R_LG, R_SM};

/// The content of a dialog above its button row: it scrolls when the window
/// is smaller than `need`.
pub(crate) fn scrolling(ui: &mut Ui, tk: &Tokens, r: Rect, need: Vec2, add: impl FnOnce(&mut Ui, Rect)) {
    let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(Align::Min)));
    cu.set_clip_rect(r.intersect(ui.clip_rect()));
    qt_scroll_style(&mut cu, tk);
    let out = egui::ScrollArea::both().auto_shrink([false, false]).show(&mut cu, |ui| {
        // The scroll bar at the right may cover the empty margin there.
        let wide = ui.available_width();
        let size = Vec2::new(if need.x - wide <= 16.0 { wide } else { need.x }, need.y);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        add(ui, r);
    });
    qt_scroll_bars(&cu, &out, tk);
}

// --------------------------------------------------------------------- About

type Rows = &'static [(&'static str, &'static str)];

pub(crate) const ABOUT: [(&str, Rows); 4] = [
    ("View Modes", &[("Task View", "one row per task"), ("Core View", "expandable rows per CPU core")]),
    (
        "Controls",
        &[
            ("Left-click", "place / drag cursor"),
            ("Ctrl+Wheel", "zoom in / out · Scroll: pan"),
            ("Ctrl+0", "fit to window"),
            ("Ctrl+R", "zoom to cursor range"),
            ("Tab / Shift+Tab", "cycle to next / previous task segment"),
        ],
    ),
    (
        "Application",
        &[
            ("Product", "BTFViewer"),
            ("Purpose", "Portable BTF trace analysis and evidence reports"),
            ("AI", "Optional AI-assisted investigation"),
            ("Runtime", "Rust · egui desktop application"),
        ],
    ),
    ("License", &[("License", "MIT License")]),
];

/// The app's icon.
pub(crate) fn app_icon(ui: &Ui, r: Rect) {
    let svg = egui::ImageSource::Bytes { uri: "bytes://app_icon.svg".into(), bytes: crate::icons::APP_ICON_SVG.as_bytes().into() };
    egui::Image::new(svg).fit_to_exact_size(r.size()).paint_at(ui, r);
}

/// Draws the About window; false when it was closed.
pub(crate) fn about(ctx: &egui::Context, tk: &Tokens, px: f32) -> bool {
    let (body, title, sect) = (reg(px), bld((px * 1.7).round()), bld((px * 0.82).round()));
    let key = semi(px);
    let probe = Ui::new(ctx.clone(), Id::unique("about_measure"), egui::UiBuilder::new().invisible());
    let line = |f: &egui::FontId| qt_line_h(&probe, f.size);
    let (row, title_h, sect_h) = (line(&body), line(&title), line(&sect));
    let key_w = ABOUT.iter().flat_map(|b| b.1).map(|r| adv(&probe, r.0, &key)).fold(0.0, f32::max).ceil();
    let block_h = |rows: Rows| 26.0 + sect_h + 8.0 + rows.len() as f32 * (row + 6.0) - 6.0;
    let header_h = 24.0 + 72.0 + 10.0 + title_h + 4.0 + row + 22.0;
    let blocks_h: f32 = ABOUT.iter().map(|b| block_h(b.1) + 10.0).sum::<f32>() - 10.0;
    let info_h = header_h + blocks_h + 16.0;
    let widest = ABOUT.iter().flat_map(|b| b.1).map(|r| adv(&probe, r.1, &body)).fold(0.0, f32::max).ceil();
    drop(probe);
    let foot_h = control_h(px) + 28.0;
    let need = Vec2::new((40.0 + 32.0 + key_w + 18.0 + widest).max(px * 42.0), info_h);
    let (mut open, mut close) = (true, false);
    let w = crate::win::Client { id: Id::unique("about_dialog"), title: "About BTFViewer", size: need + Vec2::new(0.0, foot_h), min: Vec2::new(380.0, 260.0), modal: true, fill: tk.win_bg };
    crate::win::client(ctx, w, &mut open, |ui, r| {
        let (top, foot) = r.split_top_bottom_at_y(r.bottom() - foot_h);
        scrolling(ui, tk, top, need, |ui, r| {
            let icon = Rect::from_min_size(Pos2::new((r.center().x - 36.0).floor(), r.top() + 24.0), Vec2::splat(72.0));
            app_icon(ui, icon);
            let mut y = icon.bottom() + 10.0;
            let mut centred = |s: &str, h: f32, f: egui::FontId, c: Color32| {
                let at = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), h));
                qt_text(ui, ui.painter(), at.center().x.floor(), at, Align::Center, s, f, c);
                y += h + 4.0;
            };
            centred("BTFViewer", title_h, title.clone(), tk.fg);
            centred(&format!("Portable BTF trace analysis and evidence reports · v{}", crate::app::APP_VERSION), row, body.clone(), tk.fg_dim);
            let mut y = r.top() + header_h;
            for (name, rows) in ABOUT {
                let b = Rect::from_min_size(Pos2::new(r.left() + 20.0, y), Vec2::new(r.width() - 40.0, block_h(rows)));
                ui.painter().rect(b, R_LG, tk.win_base, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
                let at = b.min + Vec2::new(16.0, 13.0);
                let g = spaced_galley(ui, &name.to_uppercase(), sect.clone(), tk.fg_dim, 0.06);
                ui.painter().galley(at, g, tk.fg_dim);
                let mut line = Rect::from_min_size(at + Vec2::new(0.0, sect_h + 8.0), Vec2::new(b.width() - 32.0, row));
                for (k, v) in rows {
                    text_at(ui, line, k, key.clone(), tk.fg);
                    text_at(ui, line.with_min_x(line.left() + key_w + 18.0), v, body.clone(), tk.fg_dim);
                    line = line.translate(Vec2::new(0.0, row + 6.0));
                }
                y = b.bottom() + 10.0;
            }
        });
        close = foot_button(ui, tk, px, foot, "Close");
    });
    open && !close
}

/// The button at the right of `foot`, which Enter clicks too.
fn foot_button(ui: &mut Ui, tk: &Tokens, px: f32, foot: Rect, s: &str) -> bool {
    ui.painter().hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, tk.sep));
    let size = Vec2::new((btn_w(ui, px, s) + 4.0).max(84.0), control_h(px));
    let b = Rect::from_min_size(Pos2::new(foot.right() - 18.0 - size.x, (foot.center().y - size.y / 2.0).round()), size);
    let id = ui.scope_id().with(s);
    qprimary_at(ui, tk, px, b, s, true, id).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
}

// ----------------------------------------------------------------- Shortcuts

/// In the two columns: the first four, the last four.
pub(crate) const SHORTCUTS: [(&str, Rows); 8] = [
    (
        "File",
        &[
            ("Ctrl+O", "Open .btf trace file"),
            ("Ctrl+W", "Close active tab"),
            ("Ctrl+Tab", "Next trace tab"),
            ("Ctrl+Shift+Tab", "Previous trace tab"),
            ("S / Ctrl+S", "Open Snapshot Editor"),
            ("Ctrl+Shift+S", "Save viewport as SVG"),
            ("Ctrl+Shift+C", "Copy viewport to clipboard"),
            ("Ctrl+Shift+E", "Export… (workspace · Perfetto · BTF slice)"),
            ("Ctrl+Q", "Quit (Alt+F4 also works on Windows)"),
        ],
    ),
    (
        "Edit",
        &[
            ("Ctrl+Z", "Undo last cursor / mark change"),
            ("Ctrl+Y / Ctrl+Shift+Z", "Redo"),
        ],
    ),
    (
        "View / Zoom",
        &[
            ("+ / = / Ctrl++", "Zoom in"),
            ("- / _ / Ctrl+-", "Zoom out (until Fit)"),
            ("Ctrl+0 / F", "Fit entire trace to window"),
            ("Ctrl+R", "Zoom to earliest–latest cursor"),
            ("Ctrl+,", "Open Settings"),
            ("Ctrl+K", "Command palette"),
            ("? / F1", "Keyboard & Mouse Shortcuts (this dialog)"),
            ("Shift+F", "Toggle Focus Mode"),
            ("Esc", "Exit Focus Mode (or stop guided demo)"),
            ("G", "Toggle grid lines on/off"),
            ("I", "Toggle STI event rows on/off"),
            ("D", "Toggle dark / light theme"),
            ("1", "Task View"),
            ("2", "Core View"),
            ("H", "Horizontal layout"),
            ("V", "Vertical layout"),
            ("Dbl-click ruler", "Fit entire trace"),
            ("Dbl-click segment", "Zoom to segment; repeat to restore previous zoom"),
            ("Dbl-click label edge", "Auto-fit label column width"),
        ],
    ),
    (
        "Navigation",
        &[
            ("Ctrl+Home", "Jump to trace start"),
            ("Ctrl+End", "Jump to trace end"),
            ("Ctrl+G", "Jump to specific time"),
            ("← / →", "Scroll time / row axis"),
            ("↑ / ↓", "Scroll row / time axis"),
            ("Shift+← / →", "Prev/next boundary (horiz)"),
            ("Shift+↑ / ↓", "Prev/next boundary (vert)"),
            ("Tab", "Next task segment"),
            ("Shift+Tab", "Previous task segment"),
        ],
    ),
    (
        "Cursors",
        &[
            ("Left-click (near cursor)", "Remove that cursor"),
            ("Left-click (elsewhere)", "Place cursor (Shift = snap to segment boundary)"),
            ("Right-click", "Context menu (Remove nearest cursor)"),
            ("Right-click on segment", "Context menu"),
            ("Shift+Right-click", "Clear all cursors"),
            ("C", "Place cursor at pointer (falls back to centre)"),
            ("Shift+C", "Clear all cursors"),
            ("× in status bar", "Delete that cursor"),
        ],
    ),
    (
        "Find",
        &[
            ("Ctrl+F", "Open Find bar"),
            ("F3", "Find next"),
            ("Shift+F3", "Find previous"),
        ],
    ),
    (
        "Marks",
        &[
            ("B / Ctrl+B", "Add bookmark at current cursor"),
            ("Shift+B", "Clear all bookmarks"),
            ("A / Ctrl+Shift+B", "Add annotation at current cursor"),
            ("Shift+A", "Clear all annotations"),
            ("Gold ▼ on ruler", "Bookmark flag"),
            ("Orange ◆ on ruler", "Annotation flag"),
        ],
    ),
    (
        "Mouse / Trackpad",
        &[
            ("Scroll wheel", "Pan vertically (rows)"),
            ("Shift+Scroll", "Pan horizontally (time)"),
            ("Ctrl+Scroll", "Zoom in/out around cursor"),
            ("Two-finger pinch (macOS)", "Zoom in/out"),
            ("Left-drag (on background)", "Pan timeline"),
            ("Middle-click-drag", "Draw time-range selection band → zoom"),
            ("Ctrl+Left-drag", "Measure time between two points; stays until deleted in the Marks panel (release Ctrl first to discard)"),
            ("Left-click (timeline)", "Place cursor at click position"),
            ("Shift+Left-click", "Snap cursor to nearest segment boundary"),
            ("Right-click (timeline)", "Context menu (Remove nearest cursor)"),
            ("Shift+Right-click", "Clear all cursors"),
            ("Double-click (ruler)", "Fit entire trace"),
            ("Double-click (segment)", "Zoom to that segment; repeat to restore previous zoom"),
            ("Left-drag (label edge)", "Resize label column"),
            ("Double-click (label edge)", "Auto-fit label column width"),
            ("Left-drag (cursor line)", "Drag cursor to new position"),
            ("Left-drag (mark flag)", "Move bookmark / annotation"),
            ("Left-drag (measurement)", "Move it, also to another row; an end moves only that end (Shift snaps)"),
        ],
    ),
];

pub(crate) enum Shortcuts {
    Open,
    Closed,
    /// Its banner was clicked.
    Reference,
}

pub(crate) fn shortcuts(ctx: &egui::Context, tk: &Tokens, base: f32) -> Shortcuts {
    const BANNER: &str = "Statistics Reference";
    const ABOUT_IT: &str = "What every number means, and how it is computed";
    let probe = Ui::new(ctx.clone(), Id::unique("shortcuts_measure"), egui::UiBuilder::new().invisible());
    let f = reg(base);
    let line = qt_line_h(&probe, base);
    let pitch = line + 8.0;
    let head_h = line + 14.0;
    const AFTER: f32 = 12.0;
    let sides = [&SHORTCUTS[..4], &SHORTCUTS[4..]];
    // Of each column: its keys, all of it.
    let widths = sides.map(|side| {
        let rows = || side.iter().flat_map(|s| s.1);
        let keys = (rows().map(|r| keys_w(&probe, base, r.0)).fold(0.0, f32::max) + 14.0).round();
        (keys, (keys + rows().map(|r| adv(&probe, r.1, &f)).fold(0.0, f32::max)).ceil() + 2.0)
    });
    drop(probe);
    let rows = |side: &[(&str, Rows)]| side.iter().map(|s| s.1.len() as f32 * pitch + head_h + AFTER).sum::<f32>();
    let banner_h = line + 22.0;
    let table = sides.iter().map(|s| rows(s)).fold(0.0, f32::max);
    let info_h = |table: f32| 16.0 + banner_h + 10.0 + table + 6.0;
    let foot_h = control_h(base) + 28.0;
    const GAP: f32 = 36.0;
    let size = Vec2::new((20.0 + widths[0].1 + GAP + widths[1].1 + 24.0).max(780.0), info_h(table) + foot_h);
    let (mut open, mut out) = (true, Shortcuts::Open);
    let w = crate::win::Client { id: Id::unique("shortcuts_dialog"), title: "Keyboard & Mouse Shortcuts", size, min: Vec2::new(420.0, 260.0), modal: true, fill: tk.win_bg };
    crate::win::client(ctx, w, &mut open, |ui, r| {
        let (top, foot) = r.split_top_bottom_at_y(r.bottom() - foot_h);
        // One below the other, where there is no room for both columns.
        let stacked = top.width() + 1.0 < size.x;
        let need = match stacked {
            false => Vec2::new(size.x, info_h(table)),
            true => Vec2::new(44.0 + widths[0].1.max(widths[1].1), info_h(sides.iter().map(|s| rows(s)).sum())),
        };
        scrolling(ui, tk, top, need, |ui, r| {
            let b = Rect::from_min_size(r.min + Vec2::new(20.0, 16.0), Vec2::new(r.width() - 40.0, banner_h));
            let resp = ui.interact(b, ui.scope_id().with("reference"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let fill = tk.wash(tk.accent_ui);
            ui.painter().rect(b, R_LG, if resp.hovered() { mix(fill, tk.accent_ui, 0.1) } else { fill }, Stroke::new(1.0, tk.wash_border(tk.accent_ui)), StrokeKind::Inside);
            let ink = readable_on(fill, tk.accent_ui, 4.5);
            let said = text_at(ui, b.with_min_x(b.left() + 16.0), BANNER, semi(base), ink);
            text_at(ui, b.with_min_x(said.right() + 12.0), ABOUT_IT, f.clone(), readable_on(fill, tk.fg_dim, 4.5));
            chevron(ui.painter(), Pos2::new(b.right() - 18.0, b.center().y), 9.0, 0.75, ink);
            if resp.clicked() {
                out = Shortcuts::Reference;
            }
            let mut x = r.left() + 20.0;
            // The columns share the room there is to spare.
            let spare = ((r.width() - size.x) / 2.0).max(0.0);
            let widest = widths[0].0.max(widths[1].0);
            let mut y = b.bottom() + 10.0;
            for (side, (keys, w)) in sides.iter().zip(widths) {
                let (keys, w) = if stacked { (widest, r.width() - 44.0) } else { (keys, w) };
                for (name, rows) in side.iter() {
                    let head = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, head_h));
                    text_at(ui, head, name, bld(base), tk.fg);
                    ui.painter().hline(head.x_range(), head.bottom() - 2.0, Stroke::new(1.0, tk.sep));
                    y = head.bottom() + 2.0;
                    for (k, v) in rows.iter() {
                        let at = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, pitch));
                        if ui.is_rect_visible(at) {
                            paint_keys(ui, tk, base, at, k);
                            text_at(ui, at.with_min_x(x + keys), v, f.clone(), tk.fg);
                        }
                        y += pitch;
                    }
                    y += AFTER - 2.0;
                }
                if !stacked {
                    (x, y) = (x + w + GAP + spare, b.bottom() + 10.0);
                }
            }
        });
        if foot_button(ui, tk, base, foot, "OK") {
            out = Shortcuts::Closed;
        }
    });
    match out {
        Shortcuts::Open if !open => Shortcuts::Closed,
        out => out,
    }
}

/// A shortcut in parts: each key of it (true), and what stands between them.
/// What is no key, like "Scroll wheel", is one part.
fn key_parts(s: &str) -> Vec<(&str, bool)> {
    let plain = s.contains("click") || s.contains("Scroll") || s.contains("drag") || s.contains("pinch") || s.contains(" on ") || s.contains(" in ");
    if plain {
        return vec![(s, false)];
    }
    let mut out = vec![];
    for (i, one) in s.split(" / ").enumerate() {
        if i > 0 {
            out.push(("/", false));
        }
        let mut rest = one;
        // "Ctrl++" is Ctrl and "+".
        while let Some(at) = rest.find('+').filter(|at| *at > 0 && at + 1 < rest.len()) {
            out.push((&rest[..at], true));
            rest = &rest[at + 1..];
        }
        out.push((rest, true));
    }
    out
}

fn key_font(px: f32) -> egui::FontId {
    reg((px * 0.88).round())
}

fn part_w(ui: &Ui, px: f32, (s, key): (&str, bool)) -> f32 {
    if key {
        (adv(ui, s, &key_font(px)).ceil() + 12.0).max((px * 1.6).round())
    } else {
        adv(ui, s, &reg(px)).ceil()
    }
}

pub(crate) fn keys_w(ui: &Ui, px: f32, s: &str) -> f32 {
    let parts = key_parts(s);
    parts.iter().map(|p| part_w(ui, px, *p) + 4.0).sum::<f32>() - 4.0
}

/// The keys of a shortcut, each on a small cap.
pub(crate) fn paint_keys(ui: &Ui, tk: &Tokens, px: f32, at: Rect, s: &str) {
    let mut x = at.left();
    for part in key_parts(s) {
        let r = Rect::from_min_size(Pos2::new(x, at.top()), Vec2::new(part_w(ui, px, part), at.height()));
        if part.1 {
            let cap = Rect::from_center_size(r.center(), Vec2::new(r.width(), at.height() - 4.0));
            ui.painter().rect(cap, R_SM, tk.mid, Stroke::new(1.0, tk.control_border), StrokeKind::Inside);
            qt_text(ui, ui.painter(), cap.center().x, cap, Align::Center, part.0, key_font(px), tk.fg);
        } else {
            text_at(ui, r, part.0, reg(px), tk.fg_dim);
        }
        x = r.right() + 4.0;
    }
}
