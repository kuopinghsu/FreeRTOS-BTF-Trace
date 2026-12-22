//! The About and "Keyboard & Mouse Shortcuts" windows (`_AboutDialog`,
//! `_on_keyboard_shortcuts`).

use egui::{Align, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::compare_dialog::{qt_fm, qt_line_h, qt_text};
use crate::notebook_dialog::{adv, bld, qt_scroll_bars, qt_scroll_style, reg, semi, text_at};
use crate::theme::{hex, Tokens};

/// The content of a dialog above its button row: it scrolls when the window
/// is smaller than `need`.
fn scrolling(ui: &mut Ui, tk: &Tokens, r: Rect, need: Vec2, add: impl FnOnce(&mut Ui, Rect)) {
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
            ("Ctrl+Wheel", "zoom in / out  ·  Scroll — pan"),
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
            ("Runtime", "Rust  *  egui desktop application"),
        ],
    ),
    ("License", &[("License", "MIT License")]),
];

struct AboutColors {
    header: Color32,
    bg: Color32,
    sep: Color32,
    title: Color32,
    sub: Color32,
    section: Color32,
    key: Color32,
    body: Color32,
    button: Color32,
    hover: Color32,
    block: Color32,
    border: Color32,
}

fn about_colors(dark: bool) -> AboutColors {
    let c = if dark {
        [0x1E1E1E, 0x252526, 0x3A3A3A, 0xFFFFFF, 0x9E9E9E, 0x5B9BD5, 0x7EC8E3, 0xD4D4D4, 0x0E4D80, 0x1565C0, 0x2B2B2C, 0x3A3A3A]
    } else {
        [0xF0F0F0, 0xFAFAFA, 0xCCCCCC, 0x1E1E1E, 0x666666, 0x005A9E, 0x005A9E, 0x333333, 0x005A9E, 0x1472B5, 0xFFFFFF, 0xD5D5D5]
    };
    let [header, bg, sep, title, sub, section, key, body, button, hover, block, border] = c.map(hex);
    AboutColors { header, bg, sep, title, sub, section, key, body, button, hover, block, border }
}

/// Draws the About window; false when it was closed.
pub(crate) fn about(ctx: &egui::Context, tk: &Tokens, ui_pt: f32) -> bool {
    let c = about_colors(tk.dark);
    let pt = ui_pt.round().clamp(6.0, 24.0);
    // `_ui_font_stylesheet_size`: 11 px at 8 pt.
    let px = |scale: f32| ((pt * scale).round_ties_even().max(6.0) * 11.0 / 8.0).round_ties_even();
    let (body, title, sect) = (reg(px(1.0)), bld(px(1.75)), bld(px(0.85)));
    let key = semi(body.size);
    let probe = Ui::new(ctx.clone(), Id::unique("about_measure"), egui::UiBuilder::new().invisible());
    let line = |f: &egui::FontId| qt_line_h(&probe, f.size);
    let (row, title_h, sect_h) = (line(&body), line(&title), line(&sect) + 2.0);
    let key_w = adv(&probe, "Tab / Shift+Tab", &body).floor() + 8.0;
    let block_h = |rows: Rows| 22.0 + sect_h + 8.0 + rows.len() as f32 * (row + 4.0) - 4.0;
    let header_h = 32.0 + 72.0 + 8.0 + title_h + 8.0 + row + 24.0;
    let blocks_h: f32 = ABOUT.iter().map(|b| block_h(b.1) + 10.0).sum::<f32>() - 10.0;
    let info_h = header_h + 1.0 + 32.0 + blocks_h + 1.0;
    let button = Vec2::new((adv(&probe, "Close", &body).floor() + 44.0).max(88.0), (qt_fm(&probe, &body).1 + 14.0).max(24.0));
    drop(probe);
    // Width to height is 1.28; the button row takes what that adds.
    let foot_h = 26.0 + button.y + 28.0 * pt / 8.0;
    let size = Vec2::new(((info_h + foot_h) * 1.28).round(), info_h + foot_h);
    let (mut open, mut close) = (true, false);
    let w = crate::win::Client { id: Id::unique("about_dialog"), title: "About BTFViewer", size, min: Vec2::new(380.0 * pt / 8.0, 240.0), modal: true, fill: c.bg };
    crate::win::client(ctx, w, &mut open, |ui, r| {
        let (top, foot) = r.split_top_bottom_at_y(r.bottom() - foot_h);
        // The widest row: its text is on one line.
        let widest = ABOUT.iter().flat_map(|b| b.1).map(|(_, v)| adv(ui, v, &body)).fold(0.0, f32::max);
        let need = Vec2::new(24.0 + 13.0 + key_w + 16.0 + widest.ceil() + 13.0 + 24.0, info_h);
        scrolling(ui, tk, top, need, |ui, r| {
            let head = Rect::from_min_size(r.min, Vec2::new(r.width(), header_h));
            ui.painter().rect_filled(head, 0.0, c.header);
            let mid = head.center().x;
            let icon = Rect::from_min_size(Pos2::new((mid - 36.0).floor(), head.top() + 32.0), Vec2::splat(72.0));
            let svg = egui::ImageSource::Bytes { uri: "bytes://app_icon.svg".into(), bytes: crate::icons::APP_ICON_SVG.as_bytes().into() };
            egui::Image::new(svg).fit_to_exact_size(icon.size()).paint_at(ui, icon);
            let mut y = icon.bottom() + 8.0;
            let mut centred = |s: &str, h: f32, f: egui::FontId, c: Color32| {
                let r = Rect::from_min_size(Pos2::new(head.left(), y - 0.5), Vec2::new(head.width(), h));
                qt_text(ui, ui.painter(), mid.floor(), r, Align::Center, s, f, c);
                y += h + 8.0;
            };
            centred("BTFViewer", title_h, title.clone(), c.title);
            centred(&format!("Portable BTF trace analysis and evidence reports  *  v{}", crate::app::APP_VERSION), row, body.clone(), c.sub);
            let sep = |y: f32| ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 1.0)), 0.0, c.sep);
            sep(head.bottom());
            let mut y = head.bottom() + 17.0;
            for (name, rows) in ABOUT {
                let b = Rect::from_min_size(Pos2::new(r.left() + 24.0, y), Vec2::new(r.width() - 48.0, block_h(rows)));
                ui.painter().rect(b.shrink(0.5), 8.5, c.block, Stroke::new(1.0, c.border), StrokeKind::Middle);
                let at = b.min + Vec2::new(13.0, 11.0);
                // `letter-spacing: 1px`
                let mut job = egui::text::LayoutJob::default();
                job.append(&name.to_uppercase(), 0.0, egui::TextFormat { font_id: sect.clone(), color: c.section, extra_letter_spacing: 1.0, ..Default::default() });
                let g = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter().galley(at + Vec2::new(2.0, ((sect_h - 2.0 - g.size().y) / 2.0).max(0.0)), g, c.section);
                let mut line = Rect::from_min_size(at + Vec2::new(0.0, sect_h + 8.0), Vec2::new(b.width() - 26.0, row));
                for (k, v) in rows {
                    text_at(ui, line, k, key.clone(), c.key);
                    text_at(ui, line.with_min_x(line.left() + key_w + 16.0), v, body.clone(), c.body);
                    line = line.translate(Vec2::new(0.0, row + 4.0));
                }
                y = b.bottom() + 10.0;
            }
            sep(r.bottom() - 1.0);
        });
        let b = Rect::from_min_size(Pos2::new(foot.right() - 16.0 - button.x, (foot.top() + 10.0 + (foot_h - 26.0 - button.y) / 2.0).round()), button);
        let resp = ui.interact(b, ui.scope_id().with("close"), Sense::click());
        ui.painter().rect_filled(b, 4.0, if resp.hovered() { c.hover } else { c.button });
        qt_text(ui, ui.painter(), b.center().x, b, Align::Center, "Close", semi(body.size), Color32::WHITE);
        close = resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    open && !close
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
            ("Ctrl+Left-drag", "Measure time between two points (double-arrow ruler + Δtime)"),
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
    const BANNER: &str = "Statistics Reference — full documentation for every stat →";
    let (head_c, key_c, body_c, bg) = if tk.dark { (hex(0xFFD700), hex(0x7EC8E3), hex(0xD4D4D4), hex(0x2D2D2D)) } else { (hex(0xB8860B), hex(0x005A8E), hex(0x333333), hex(0xF5F5F5)) };
    let probe = Ui::new(ctx.clone(), Id::unique("shortcuts_measure"), egui::UiBuilder::new().invisible());
    let f = reg(base);
    let line = qt_line_h(&probe, base);
    let pitch = line + 6.0;
    let sides = [&SHORTCUTS[..4], &SHORTCUTS[4..]];
    // Of each column: its keys, all of it.
    let widths = sides.map(|side| {
        let widest = |pick: fn(&(&'static str, &'static str)) -> &'static str| side.iter().flat_map(|s| s.1).map(|r| adv(&probe, pick(r), &f)).fold(0.0, f32::max);
        let keys = (widest(|r| r.0) + 11.0).round();
        (keys, (3.0 + keys + widest(|r| r.1) + 3.0).ceil())
    });
    drop(probe);
    let rows = |side: &[(&str, Rows)]| side.iter().map(|s| (s.1.len() + 1) as f32 * pitch + 5.0).sum::<f32>();
    let banner_h = line + 22.0;
    let table = sides.iter().map(|s| rows(s)).fold(0.0, f32::max);
    let info_h = 12.0 + banner_h + 12.0 + table;
    let button = Vec2::new(48.0f32.max(base * 48.0 / 11.0), line + 14.0);
    let foot_h = 21.0 + button.y + 12.0;
    let size = Vec2::new((16.0 + widths[0].1 + 20.0 + widths[1].1 + 16.0).max(780.0), info_h + foot_h);
    let (mut open, mut out) = (true, Shortcuts::Open);
    let w = crate::win::Client { id: Id::unique("shortcuts_dialog"), title: "Keyboard & Mouse Shortcuts", size, min: Vec2::new(420.0, 260.0), modal: true, fill: tk.win_bg };
    crate::win::client(ctx, w, &mut open, |ui, r| {
        let (top, foot) = r.split_top_bottom_at_y(r.bottom() - foot_h);
        scrolling(ui, tk, top, Vec2::new(size.x, info_h), |ui, r| {
            let b = Rect::from_min_size(r.min + Vec2::new(16.0, 12.0), Vec2::new(r.width() - 32.0, banner_h));
            let resp = ui.interact(b, ui.scope_id().with("reference"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().rect(b.shrink(0.5), 8.5, if resp.hovered() { tk.tb_hover } else { bg }, Stroke::new(1.0, key_c), StrokeKind::Middle);
            text_at(ui, b.with_min_x(b.left() + 17.0), BANNER, semi(base), key_c);
            if resp.clicked() {
                out = Shortcuts::Reference;
            }
            let mut x = r.left() + 19.0;
            // The columns share the room there is to spare.
            let spare = ((r.width() - size.x) / 2.0).max(0.0);
            for (side, (keys, w)) in sides.iter().zip(widths) {
                let mut y = b.bottom() + 13.25;
                for (name, rows) in side.iter() {
                    y += 5.0;
                    let at = |y: f32, x: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, pitch));
                    text_at(ui, at(y, x), name, bld(base), head_c);
                    for (k, v) in rows.iter() {
                        y += pitch;
                        text_at(ui, at(y, x), k, f.clone(), tk.fg);
                        text_at(ui, at(y, x + keys), v, f.clone(), body_c);
                    }
                    y += pitch;
                }
                x += w + 20.0 + spare;
            }
        });
        let b = Rect::from_min_size(foot.max - Vec2::new(16.0, 12.0) - button, button);
        let resp = ui.interact(b, ui.scope_id().with("ok"), Sense::click());
        let fill = if resp.is_pointer_button_down_on() {
            tk.tb_pressed
        } else if resp.hovered() {
            tk.tb_hover
        } else {
            tk.mid
        };
        // The default button.
        ui.painter().rect(b.shrink(0.5), 5.5, fill, Stroke::new(1.0, tk.accent_ui), StrokeKind::Middle);
        qt_text(ui, ui.painter(), b.center().x, b, Align::Center, "OK", f.clone(), tk.fg);
        if resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            out = Shortcuts::Closed;
        }
    });
    match out {
        Shortcuts::Open if !open => Shortcuts::Closed,
        out => out,
    }
}
