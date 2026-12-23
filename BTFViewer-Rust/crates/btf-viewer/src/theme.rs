//! The look of the app: the colours a theme sets, those that follow from
//! them, corner radii and control sizes; and the colours of tasks, cores and
//! events (`timeline_util`), which are the same in every theme.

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

/// `a` moved toward `b` by `t` (0 to 1); opaque.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// The WCAG relative luminance, from 0 (black) to 1 (white).
pub fn luminance(c: Color32) -> f32 {
    let ch = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

/// The WCAG contrast of two colours, from 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Black or white, whichever reads better on `bg`.
pub fn text_on(bg: Color32) -> Color32 {
    let (black, white) = (hex(0x10131A), Color32::WHITE);
    if contrast(black, bg) >= contrast(white, bg) {
        black
    } else {
        white
    }
}

/// `ink` moved away from `bg` until it reads on it at `min`.
pub fn readable_on(bg: Color32, ink: Color32, min: f32) -> Color32 {
    if contrast(ink, bg) >= min {
        return ink;
    }
    let pole = if contrast(Color32::BLACK, bg) >= contrast(Color32::WHITE, bg) { Color32::BLACK } else { Color32::WHITE };
    (1..=16).map(|k| mix(ink, pole, k as f32 / 16.0)).find(|c| contrast(*c, bg) >= min).unwrap_or(pole)
}

// ---------------------------------------------------------------- shape and size

/// Corner radii: chips and list rows, controls, cards and lists, windows.
pub const R_SM: f32 = 5.0;
pub const R_MD: f32 = 7.0;
pub const R_LG: f32 = 10.0;
pub const R_WIN: f32 = 12.0;

/// The height of buttons, fields and combo boxes at a text size.
pub fn control_h(px: f32) -> f32 {
    (px * 1.25 + 14.0).round().max(26.0)
}

/// The height of a row in lists, tables and menus at a text size.
pub fn row_h(px: f32) -> f32 {
    (px * 1.25 + 10.0).round().max(22.0)
}

// ---------------------------------------------------------------- the colours a theme sets

/// Makes [`Palette`] and the list of its colours that the theme editor shows.
macro_rules! palette {
    ($($section:literal { $($key:ident: $name:literal, $dark:literal, $light:literal;)* })*) => {
        /// The colours that a theme sets, for one appearance. All others follow from them.
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub struct Palette {
            $($(pub $key: Color32,)*)*
        }

        impl Palette {
            pub const DARK: Palette = Palette { $($($key: hex($dark),)*)* };
            pub const LIGHT: Palette = Palette { $($($key: hex($light),)*)* };

            pub fn get(&self, key: &str) -> Option<Color32> {
                match key {
                    $($(stringify!($key) => Some(self.$key),)*)*
                    _ => None,
                }
            }

            /// False if there is no such colour.
            pub fn set(&mut self, key: &str, c: Color32) -> bool {
                match key {
                    $($(stringify!($key) => self.$key = c,)*)*
                    _ => return false,
                }
                true
            }
        }

        /// (section, [(key, name)]), as the theme editor lists them.
        pub const PALETTE_KEYS: &[(&str, &[(&str, &str)])] = &[$(($section, &[$((stringify!($key), $name),)*]),)*];
    };
}

palette! {
    "Window" {
        window: "Window", 0x1E1F23, 0xF8F9FB;
        bar: "Menu, toolbar and side bars", 0x17181B, 0xEFF1F4;
        view: "Lists, tables and text fields", 0x17181B, 0xFFFFFF;
        view_alt: "Every other row", 0x1C1D21, 0xF5F6F8;
        raised: "Cards, menus and pop-ups", 0x26272C, 0xFFFFFF;
        border: "Borders", 0x33353B, 0xE0E3E8;
        border_strong: "Borders of controls", 0x474A52, 0xC6CBD3;
    }
    "Controls" {
        control: "Buttons", 0x2B2D32, 0xFFFFFF;
        hover: "Under the pointer", 0x35373E, 0xE8EBEF;
        pressed: "While pressed", 0x40434B, 0xDADEE5;
        selected: "Selected rows and buttons", 0x233A5E, 0xDCE8FE;
        accent: "Accent", 0x6EA8FE, 0x2563EB;
        on_accent: "Text on the accent", 0x0B1526, 0xFFFFFF;
        focus: "Focus ring", 0x6EA8FE, 0x2563EB;
    }
    "Text" {
        text: "Text", 0xE4E6EA, 0x1D2128;
        dim: "Hints and captions", 0x9FA6B2, 0x5B6472;
        disabled: "Disabled text", 0x636874, 0xA3A9B4;
        link: "Links and active icons", 0x86B7FF, 0x1D57D6;
    }
    "Status" {
        success: "Good", 0x4CC38A, 0x1B7F49;
        warning: "Warning", 0xE8B04B, 0x95600F;
        danger: "Problem", 0xF2706A, 0xCF3434;
    }
    "Timeline" {
        tl_ruler: "Time ruler", 0x1B1C20, 0xF1F3F6;
        tl_labels: "Task names", 0x1B1C20, 0xF8F9FB;
        tl_row: "Rows", 0x1F2025, 0xFFFFFF;
        tl_row_alt: "Every other row", 0x25262B, 0xF6F7F9;
        tl_grid: "Lines between rows", 0x2E3036, 0xE4E7EC;
        tl_text: "Text", 0xD6D9DF, 0x2B313B;
        tl_sti: "Event rows", 0x1B1E2B, 0xF0F5FB;
        tl_core: "Core rows", 0x272A3A, 0xE6EDF8;
    }
}

impl Palette {
    pub const fn base(dark: bool) -> Palette {
        if dark {
            Palette::DARK
        } else {
            Palette::LIGHT
        }
    }
}

/// A theme: its colours in the light and in the dark appearance.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub name: String,
    pub light: Palette,
    pub dark: Palette,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { name: "BTFViewer".into(), light: Palette::LIGHT, dark: Palette::DARK }
    }
}

impl Theme {
    pub fn palette(&self, dark: bool) -> &Palette {
        if dark {
            &self.dark
        } else {
            &self.light
        }
    }

    pub fn palette_mut(&mut self, dark: bool) -> &mut Palette {
        if dark {
            &mut self.dark
        } else {
            &mut self.light
        }
    }
}

/// The tokens of the theme in use: light, dark.
static ACTIVE: std::sync::RwLock<Option<[Tokens; 2]>> = std::sync::RwLock::new(None);

// Tests run side by side: each has its own theme.
#[cfg(test)]
thread_local!(static ACTIVE_IN_TEST: std::cell::Cell<Option<[Tokens; 2]>> = const { std::cell::Cell::new(None) });

/// Uses `theme` for everything drawn from now on; None = the app's own.
pub fn use_theme(theme: Option<&Theme>) {
    let sets = theme.map(|t| [Tokens::new(&t.light, false), Tokens::new(&t.dark, true)]);
    #[cfg(test)]
    ACTIVE_IN_TEST.with(|a| a.set(sets));
    #[cfg(not(test))]
    if let Ok(mut a) = ACTIVE.write() {
        *a = sets;
    }
}

/// The colours of the app in one appearance.
pub fn tokens(dark: bool) -> Tokens {
    #[cfg(test)]
    let sets = ACTIVE_IN_TEST.with(std::cell::Cell::get).or(ACTIVE.read().ok().and_then(|a| *a));
    #[cfg(not(test))]
    let sets = ACTIVE.read().ok().and_then(|a| *a);
    match sets {
        Some(sets) => sets[usize::from(dark)],
        None => Tokens::new(&Palette::base(dark), dark),
    }
}

/// The colours in use: those of the theme, and those that follow from them.
#[derive(Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    /// Primary buttons, checked boxes, the marked part of a bar.
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    /// The accent as text, icons and thin lines on the window.
    pub accent_ui: Color32,
    pub focus: Color32,
    pub win_bg: Color32,
    pub win_base: Color32,
    pub view_alt: Color32,
    /// The bars around the pages.
    pub bar: Color32,
    /// Buttons and other raised controls.
    pub mid: Color32,
    pub fg: Color32,
    pub fg_dim: Color32,
    pub menu_bg: Color32,
    pub sep: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selected: Color32,
    /// Text on [`Tokens::selected`].
    pub on_selected: Color32,
    pub tb_disabled: Color32,
    pub control_border: Color32,
    pub input_bg: Color32,
    pub sb_handle: Color32,
    pub sb_handle_hov: Color32,
    pub sem_ok: Color32,
    pub sem_warn: Color32,
    pub sem_err: Color32,
    pub icon_tint: Color32,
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

impl Tokens {
    pub fn new(p: &Palette, dark: bool) -> Tokens {
        Tokens {
            dark,
            accent: p.accent,
            accent_hover: mix(p.accent, if dark { Color32::WHITE } else { Color32::BLACK }, 0.14),
            on_accent: p.on_accent,
            accent_ui: p.link,
            focus: p.focus,
            win_bg: p.window,
            win_base: p.view,
            view_alt: p.view_alt,
            bar: p.bar,
            mid: p.control,
            fg: p.text,
            fg_dim: p.dim,
            menu_bg: p.raised,
            sep: p.border,
            hover: p.hover,
            pressed: p.pressed,
            selected: p.selected,
            on_selected: readable_on(p.selected, p.text, 4.5),
            tb_disabled: p.disabled,
            control_border: p.border_strong,
            input_bg: p.view,
            sb_handle: mix(p.window, p.text, 0.26),
            sb_handle_hov: mix(p.window, p.text, 0.45),
            sem_ok: p.success,
            sem_warn: p.warning,
            sem_err: p.danger,
            icon_tint: mix(p.dim, p.text, 0.45),
            c_ruler_bg: p.tl_ruler,
            c_label_bg: p.tl_labels,
            c_row_even: p.tl_row,
            c_row_odd: p.tl_row_alt,
            c_sep: p.tl_grid,
            c_label_txt: p.tl_text,
            c_sti_bg: p.tl_sti,
            c_sti_lbl: readable_on(p.tl_labels, mix(p.tl_text, p.link, 0.4), 4.5),
            c_corner_bg: p.tl_ruler,
            c_header_txt: readable_on(p.tl_ruler, p.dim, 4.0),
            c_core_sum_bg: p.tl_core,
            c_core_sep: mix(p.tl_core, p.tl_text, 0.16),
            c_core_hdr_bg: p.tl_core,
            c_core_arrow: readable_on(p.tl_core, mix(p.dim, p.link, 0.5), 3.0),
            c_core_lbl: readable_on(p.tl_core, p.tl_text, 4.5),
            c_core_sub_even: mix(p.tl_row, p.tl_core, 0.3),
            c_core_sub_odd: mix(p.tl_row_alt, p.tl_core, 0.3),
            c_core_sub_sep: p.tl_grid,
            c_core_sub_lbl: readable_on(p.tl_labels, mix(p.tl_text, p.dim, 0.4), 4.5),
        }
    }

    /// A light wash of `c` over the window, as the background of chips and notes.
    pub fn wash(&self, c: Color32) -> Color32 {
        mix(self.win_bg, c, if self.dark { 0.16 } else { 0.1 })
    }

    /// The border that goes with [`Tokens::wash`].
    pub fn wash_border(&self, c: Color32) -> Color32 {
        mix(self.win_bg, c, if self.dark { 0.42 } else { 0.38 })
    }
}

/// Hands the look to egui, for the widgets and pop-ups that it draws itself.
pub fn apply_visuals(ctx: &egui::Context, t: &Tokens, ui_font_px: f32) {
    use egui::{CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle};
    let mut v = if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    // A little heavier than egui's own light text.
    v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::TwoCoverageMinusCoverageSq;
    v.panel_fill = t.win_bg;
    v.window_fill = t.menu_bg;
    v.extreme_bg_color = t.input_bg;
    v.faint_bg_color = t.view_alt;
    v.override_text_color = Some(t.fg);
    v.hyperlink_color = t.accent_ui;
    v.selection.bg_fill = mix(t.input_bg, t.accent, 0.4);
    v.selection.stroke = Stroke::new(1.0, t.focus);
    v.text_cursor.stroke = Stroke::new(1.5, t.focus);
    v.window_stroke = Stroke::new(1.0, t.sep);
    v.window_corner_radius = CornerRadius::same(R_WIN as u8);
    v.menu_corner_radius = CornerRadius::same(R_LG as u8);
    let shade = |a: u8| Color32::from_black_alpha(if t.dark { a } else { a / 3 });
    v.window_shadow = Shadow { offset: [0, 10], blur: 32, spread: 0, color: shade(130) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: shade(110) };
    let radius = CornerRadius::same(R_MD as u8);
    let w = &mut v.widgets;
    for (w, fill, line) in [
        (&mut w.noninteractive, t.mid, t.sep),
        (&mut w.inactive, t.mid, t.control_border),
        (&mut w.hovered, t.hover, t.control_border),
        (&mut w.active, t.pressed, t.control_border),
        (&mut w.open, t.hover, t.control_border),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke = Stroke::new(1.0, t.fg);
        w.corner_radius = radius;
        w.expansion = 0.0;
    }
    // Windows are resized at their edges and corners, without a grip.
    v.resize_corner_size = 0.0;
    // In both of egui's styles: which one it uses may follow the desktop.
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        let prop = |px: f32| FontId::new(px, FontFamily::Proportional);
        s.text_styles = [
            (TextStyle::Small, prop((ui_font_px * 0.88).round())),
            (TextStyle::Body, prop(ui_font_px)),
            (TextStyle::Button, prop(ui_font_px)),
            (TextStyle::Heading, prop((ui_font_px * 1.4).round())),
            (TextStyle::Monospace, FontId::new(ui_font_px, FontFamily::Monospace)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size = egui::vec2(28.0, 26.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.scroll.bar_width = 10.0;
        s.spacing.scroll.floating = false;
        // The pages neither fade their edges nor rubber-band.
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
