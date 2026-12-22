//! Theme tokens and colour helpers (port of `MainWindow._theme_tokens`,
//! `ui_theme.UI_THEME`, `TimelineScene.set_theme`, `timeline_util` colours).

use btf_core::names::*;
use egui::Color32;

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Shell + semantic tokens for one theme.
#[derive(Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    pub accent: Color32,
    pub win_bg: Color32,
    pub win_base: Color32,
    pub mid: Color32,
    pub fg: Color32,
    pub fg_dim: Color32,
    pub menu_bg: Color32,
    pub sep: Color32,
    pub tb_hover: Color32,
    pub tb_pressed: Color32,
    pub tb_checked_bg: Color32,
    pub tb_checked_fg: Color32,
    pub tb_disabled: Color32,
    pub status_text: Color32,
    pub control_border: Color32,
    pub input_bg: Color32,
    pub list_hover: Color32,
    pub tab_bg: Color32,
    pub tab_fg: Color32,
    pub tab_sel_bg: Color32,
    pub tab_sel_fg: Color32,
    pub tab_hover_bg: Color32,
    pub sb_bg: Color32,
    pub sb_handle: Color32,
    pub sb_handle_hov: Color32,
    pub sub_text: Color32,
    pub sem_ok: Color32,
    pub sem_warn: Color32,
    pub sem_err: Color32,
    pub workspace: Color32,
    pub surface: Color32,
    pub divider: Color32,
    pub accent_ui: Color32,
    pub on_accent: Color32,
    pub chip_accent: Color32,
    pub icon_tint: Color32,
    pub rail_glyph: Color32,
    // timeline scene
    pub c_ruler_bg: Color32,
    pub c_label_bg: Color32,
    pub c_row_even: Color32,
    pub c_row_odd: Color32,
    pub c_sep: Color32,
    pub c_label_txt: Color32,
    pub c_sti_bg: Color32,
    pub c_sti_lbl: Color32,
    pub c_corner_bg: Color32,
    pub c_header_txt: Color32,
    pub c_core_sum_bg: Color32,
    pub c_core_sep: Color32,
    pub c_core_hdr_bg: Color32,
    pub c_core_arrow: Color32,
    pub c_core_lbl: Color32,
    pub c_core_sub_even: Color32,
    pub c_core_sub_odd: Color32,
    pub c_core_sub_sep: Color32,
    pub c_core_sub_lbl: Color32,
}

pub fn tokens(dark: bool) -> Tokens {
    if dark {
        Tokens {
            dark,
            accent: hex(0x0E4D80),
            win_bg: hex(0x1E1E1E),
            win_base: hex(0x121212),
            mid: hex(0x2D2D2D),
            fg: hex(0xE6EDF5),
            fg_dim: hex(0xA6B3C4),
            menu_bg: hex(0x252526),
            sep: hex(0x444444),
            tb_hover: hex(0x3C3C3C),
            tb_pressed: hex(0x1C5A9E),
            tb_checked_bg: hex(0x0E4D80),
            tb_checked_fg: hex(0xFFFFFF),
            tb_disabled: hex(0x555555),
            status_text: hex(0xAAAAAA),
            control_border: hex(0x6B7C93),
            input_bg: hex(0x2D2D2D),
            list_hover: hex(0x3A3A3A),
            tab_bg: hex(0x2D2D2D),
            tab_fg: hex(0x888888),
            tab_sel_bg: hex(0x1E1E1E),
            tab_sel_fg: hex(0xFFFFFF),
            tab_hover_bg: hex(0x3C3C3C),
            sb_bg: hex(0x2A2A2A),
            sb_handle: hex(0x555555),
            sb_handle_hov: hex(0x777777),
            sub_text: hex(0x888888),
            sem_ok: hex(0x7dcea0),
            sem_warn: hex(0xe67e22),
            sem_err: hex(0xe74c3c),
            workspace: hex(0x151A22),
            surface: hex(0x1D2430),
            divider: hex(0x344052),
            accent_ui: hex(0x78A9FF),
            on_accent: hex(0x0B1220),
            chip_accent: hex(0x4a9eff),
            icon_tint: hex(0xCCCCCC),
            rail_glyph: hex(0x9E9E9E),
            c_ruler_bg: hex(0x2B2B2B),
            c_label_bg: hex(0x1E1E1E),
            c_row_even: hex(0x252526),
            c_row_odd: hex(0x2D2D2D),
            c_sep: hex(0x333333),
            c_label_txt: hex(0xD4D4D4),
            c_sti_bg: hex(0x1A1A2E),
            c_sti_lbl: hex(0x88AABB),
            c_corner_bg: hex(0x1A1A1A),
            c_header_txt: hex(0x888888),
            c_core_sum_bg: hex(0x2A2A3E),
            c_core_sep: hex(0x444466),
            c_core_hdr_bg: hex(0x2B2B45),
            c_core_arrow: hex(0x9999CC),
            c_core_lbl: hex(0xE0E0E0),
            c_core_sub_even: hex(0x1E1E2C),
            c_core_sub_odd: hex(0x232330),
            c_core_sub_sep: hex(0x2E2E3A),
            c_core_sub_lbl: hex(0xB0B0C0),
        }
    } else {
        Tokens {
            dark,
            accent: hex(0x005A9E),
            win_bg: hex(0xF5F5F5),
            win_base: hex(0xFFFFFF),
            mid: hex(0xE0E0E0),
            fg: hex(0x182230),
            fg_dim: hex(0x526173),
            menu_bg: hex(0xF5F5F5),
            sep: hex(0xC0C0C0),
            tb_hover: hex(0xD0D0D0),
            tb_pressed: hex(0xAACCEE),
            tb_checked_bg: hex(0xB3D1EE),
            tb_checked_fg: hex(0x005A9E),
            tb_disabled: hex(0xBBBBBB),
            status_text: hex(0x555555),
            control_border: hex(0x7A8799),
            input_bg: hex(0xFFFFFF),
            list_hover: hex(0xE8E8E8),
            tab_bg: hex(0xE0E0E0),
            tab_fg: hex(0x666666),
            tab_sel_bg: hex(0xF5F5F5),
            tab_sel_fg: hex(0x1E1E1E),
            tab_hover_bg: hex(0xD0D0D0),
            sb_bg: hex(0xEBEBEB),
            sb_handle: hex(0xBBBBBB),
            sb_handle_hov: hex(0x999999),
            sub_text: hex(0x555555),
            sem_ok: hex(0x166534),
            sem_warn: hex(0x9a4d00),
            sem_err: hex(0xc0392b),
            workspace: hex(0xF5F7FA),
            surface: hex(0xFFFFFF),
            divider: hex(0xDCE3EC),
            accent_ui: hex(0x2563EB),
            on_accent: hex(0xFFFFFF),
            chip_accent: hex(0x005A9E),
            icon_tint: hex(0x555555),
            rail_glyph: hex(0x666666),
            c_ruler_bg: hex(0xE0E0E0),
            c_label_bg: hex(0xF5F5F5),
            c_row_even: hex(0xFFFFFF),
            c_row_odd: hex(0xF2F2F2),
            c_sep: hex(0xD0D0D0),
            c_label_txt: hex(0x333333),
            c_sti_bg: hex(0xEEF3F8),
            c_sti_lbl: hex(0x3F688F),
            c_corner_bg: hex(0xE8E8E8),
            c_header_txt: hex(0x666666),
            c_core_sum_bg: hex(0xE7ECF3),
            c_core_sep: hex(0xC9D3E1),
            c_core_hdr_bg: hex(0xDDE6F2),
            c_core_arrow: hex(0x5A6E8A),
            c_core_lbl: hex(0x1E1E1E),
            c_core_sub_even: hex(0xF7F9FC),
            c_core_sub_odd: hex(0xEEF2F7),
            c_core_sub_sep: hex(0xD5DCE7),
            c_core_sub_lbl: hex(0x4E5A6C),
        }
    }
}

/// Apply the Qt QSS look to egui visuals.
pub fn apply_visuals(ctx: &egui::Context, t: &Tokens, ui_font_px: f32) {
    use egui::{CornerRadius, FontFamily, FontId, Stroke, TextStyle};
    let mut v = if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    // Qt's text is heavier than egui's linear light-mode glyph coverage:
    // use the dark-mode curve (2c − c²) in both themes.
    v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::TwoCoverageMinusCoverageSq;
    v.panel_fill = t.win_bg;
    v.window_fill = t.menu_bg;
    v.extreme_bg_color = t.input_bg;
    v.faint_bg_color = t.mid;
    v.override_text_color = Some(t.fg);
    v.hyperlink_color = t.chip_accent;
    v.selection.bg_fill = t.accent;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_stroke = Stroke::new(1.0, t.sep);
    v.window_corner_radius = CornerRadius::same(9);
    v.menu_corner_radius = CornerRadius::same(9);
    let r6 = CornerRadius::same(6);
    v.widgets.noninteractive.bg_fill = t.mid;
    v.widgets.noninteractive.weak_bg_fill = t.mid;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.sep);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.fg);
    v.widgets.inactive.bg_fill = t.mid;
    v.widgets.inactive.weak_bg_fill = t.mid;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.control_border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, t.fg);
    v.widgets.inactive.corner_radius = r6;
    v.widgets.hovered.bg_fill = t.tb_hover;
    v.widgets.hovered.weak_bg_fill = t.tb_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, t.accent_ui);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, t.fg);
    v.widgets.hovered.corner_radius = r6;
    v.widgets.active.bg_fill = t.tb_pressed;
    v.widgets.active.weak_bg_fill = t.tb_pressed;
    v.widgets.active.fg_stroke = Stroke::new(1.0, t.fg);
    v.widgets.active.corner_radius = r6;
    v.widgets.open.bg_fill = t.tb_hover;
    v.widgets.open.weak_bg_fill = t.tb_hover;
    v.widgets.open.corner_radius = r6;
    // Qt dialogs on macOS draw no size grip (resizing still works from the
    // window edges and corners).
    v.resize_corner_size = 0.0;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (
                TextStyle::Small,
                FontId::new(ui_font_px - 1.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Body,
                FontId::new(ui_font_px, FontFamily::Proportional),
            ),
            (
                TextStyle::Button,
                FontId::new(ui_font_px, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(ui_font_px * 18.0 / 11.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(ui_font_px, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.scroll.bar_width = 10.0;
        s.spacing.scroll.floating = false;
        // Qt scroll areas neither fade their edges nor rubber-band.
        s.spacing.scroll.fade.strength = 0.0;
        s.spacing.scroll.kinetic.rubber_band = false;
        s.interaction.tooltip_delay = 0.4;
    });
}

// ---------------------------------------------------------------- palettes

pub const PALETTE: [u32; 16] = [
    0x4E9AF1, 0xF1884E, 0x4EF188, 0xF14E9A, 0x9A4EF1, 0xF1D94E, 0x4EF1D9, 0xF14E4E, 0x88C057,
    0xC057C0, 0x57C0C0, 0xC09057, 0x7B68EE, 0xEE687B, 0x68EE7B, 0xEEB468,
];
pub const PALETTE_COLORBLIND: [u32; 8] = [
    0x0072B2, 0xE69F00, 0x009E73, 0xCC79A7, 0x56B4E9, 0xD55E00, 0xF0E442, 0x000000,
];
pub const PALETTE_COLORBLIND_DARK: [u32; 8] = [
    0x0072B2, 0xE69F00, 0x009E73, 0xCC79A7, 0x56B4E9, 0xD55E00, 0xF0E442, 0xFFFFFF,
];
pub const CORE_PALETTE: [u32; 16] = [
    0xFF9933, 0x33BBFF, 0x66FF88, 0xFF66AA, 0xFFEE44, 0xBB77FF, 0x44FFEE, 0xFF5555, 0xAADDFF,
    0xFFBB55, 0x88FF44, 0xFF88DD, 0x55DDBB, 0xFFAA77, 0x99BBFF, 0xDDFF77,
];
pub const STI_PALETTE: [u32; 16] = [
    0xFF6B6B, 0x6BCB77, 0x4D96FF, 0xFFD93D, 0xC77DFF, 0xFF9A3C, 0x00C9A7, 0xF72585, 0x48CAE4,
    0xE9C46A, 0xA8DADC, 0xE76F51, 0xB7E4C7, 0xCDB4DB, 0xFFAFCC, 0xBDE0FE,
];
pub const CURSOR_COLORS: [u32; 8] = [
    0xFF4444, 0x44FF88, 0x4499FF, 0xFFAA22, 0xFF44FF, 0x44FFFF, 0xFFFF44, 0xCC44FF,
];
pub const CURSOR_COLORS_LIGHT: [u32; 8] = [
    0xC62828, 0x2E7D32, 0x1565C0, 0xE65100, 0x8E24AA, 0x00838F, 0xF9A825, 0x6A1B9A,
];
pub const INTERVAL_COLORS: [u32; 10] = [
    0xE74C3C, 0x2ECC71, 0xF39C12, 0x3498DB, 0x9B59B6, 0x1ABC9C, 0xE91E63, 0xF1C40F, 0x00BCD4,
    0xFF5722,
];
pub const TAG_COLORS: [u32; 8] = [
    0xE8C84A, 0x3498DB, 0x2ECC71, 0xE74C3C, 0x9B59B6, 0x1ABC9C, 0xF39C12, 0xE91E63,
];
pub const TICK_COLOR: Color32 = hex(0xE8C84A);

pub fn cursor_color(dark: bool, i: usize) -> Color32 {
    hex(if dark {
        CURSOR_COLORS[i % 8]
    } else {
        CURSOR_COLORS_LIGHT[i % 8]
    })
}

/// `_task_color(raw)`
pub fn task_color(raw: &str, dark: bool, colorblind: bool) -> Color32 {
    let (_c, tid, name) = parse_task_name(raw);
    if is_idle_task_name(&name) {
        let idx = tid.unwrap_or_else(|| idle_task_index(&name));
        let v = [180u8, 160, 140, 120, 100, 80][idx.rem_euclid(6) as usize];
        return Color32::from_rgb(v, v, v);
    }
    if name == "TICK" {
        return TICK_COLOR;
    }
    let key = task_merge_key(raw);
    let h = crc32fast::hash(key.as_bytes()) as usize;
    if colorblind {
        let p = if dark {
            &PALETTE_COLORBLIND_DARK
        } else {
            &PALETTE_COLORBLIND
        };
        hex(p[h % p.len()])
    } else {
        hex(PALETTE[h % PALETTE.len()])
    }
}

/// `_core_color(name)`
pub fn core_color(core: &str, dark: bool, colorblind: bool) -> Color32 {
    if let Some(t) = core.strip_prefix("Core_") {
        if let Ok(n) = t.parse::<usize>() {
            if colorblind {
                let p = if dark {
                    &PALETTE_COLORBLIND_DARK
                } else {
                    &PALETTE_COLORBLIND
                };
                return hex(p[n % p.len()]);
            }
            return hex(CORE_PALETTE[n % CORE_PALETTE.len()]);
        }
    }
    hex(0xAAAAAA)
}

/// `_blended_color(raw, core)`: task colour + per-core tint (task view).
pub fn blended_color(base: Color32, core: &str) -> Color32 {
    let (tr, tg, tb, ta) = match core {
        "Core_0" => (255, 255, 255, 0),
        "Core_1" => (0, 0, 40, 40),
        "Core_2" => (0, 40, 0, 40),
        "Core_3" => (40, 0, 0, 40),
        _ => (60, 60, 60, 60),
    };
    let a = ta as f32 / 255.0;
    let m = |b: u8, t: i32| (b as f32 * (1.0 - a) + t as f32 * a) as u8;
    Color32::from_rgb(m(base.r(), tr), m(base.g(), tg), m(base.b(), tb))
}

/// `_sti_color(note)`
pub fn sti_color(note: &str) -> Color32 {
    match note {
        "take_mutex" => hex(0xE05050),
        "give_mutex" => hex(0x50C050),
        "create_mutex" => hex(0x5080E0),
        "trigger" => hex(0xC08030),
        _ => hex(STI_PALETTE[crc32fast::hash(note.as_bytes()) as usize % 16]),
    }
}

/// `_interval_color(id)`
pub fn interval_color(id: &str) -> Color32 {
    let v = parse_int_token(id, 0);
    hex(INTERVAL_COLORS[(v.unsigned_abs() % 10) as usize])
}

// ---------------------------------------------------------------- Qt colour math

fn to_hsv(c: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (
        c.r() as f32 / 255.0,
        c.g() as f32 / 255.0,
        c.b() as f32 / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        -1.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

fn from_hsv(h: f32, s: f32, v: f32, a: u8) -> Color32 {
    let h = if h < 0.0 { 0.0 } else { h };
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgba_unmultiplied(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        a,
    )
}

/// QColor::darker(f)
pub fn darker(c: Color32, f: f32) -> Color32 {
    let (h, s, v) = to_hsv(c);
    from_hsv(h, s, v * 100.0 / f, c.a())
}

/// QColor::lighter(f)
pub fn lighter(c: Color32, f: f32) -> Color32 {
    let (h, mut s, mut v) = to_hsv(c);
    v = v * f / 100.0;
    if v > 1.0 {
        s = (s - (v - 1.0)).max(0.0);
        v = 1.0;
    }
    from_hsv(h, s, v, c.a())
}

/// `_complementary_color`
pub fn complementary(c: Color32) -> Color32 {
    let (h, s, v) = to_hsv(c);
    if h < 0.0 {
        return hex(0xFFD700);
    }
    from_hsv((h + 0.5) % 1.0, s.max(0.85), v.max(0.90), 255)
}
