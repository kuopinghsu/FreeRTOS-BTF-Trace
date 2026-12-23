//! Which theme is used, and how themes are kept: in the settings file and as
//! JSON files.

use crate::kde;
use crate::settings::Rc;
use crate::theme::{Palette, Theme, PALETTE_KEYS};
use egui::Color32;
use serde_json::{json, Map, Value};

/// Light, dark, or as the desktop is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    System,
    Light,
    Dark,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Source {
    /// The app's own colours.
    #[default]
    App,
    /// One of [`kde::presets`].
    Preset(usize),
    /// The colours of the Plasma desktop, as they are when the app starts.
    Plasma,
    /// [`Look::custom`].
    Custom,
}

/// The theme that was chosen, and the one that was edited.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Look {
    pub source: Source,
    pub custom: Option<Theme>,
}

impl Look {
    pub fn load(rc: &Rc) -> Look {
        let custom = import(&rc.get("theme", "custom")).ok();
        let source = match rc.get("theme", "source").as_str() {
            "plasma" => Source::Plasma,
            "custom" if custom.is_some() => Source::Custom,
            name => kde::presets().position(|p| p == name).map_or(Source::App, Source::Preset),
        };
        Look { source, custom }
    }

    pub fn save(&self, rc: &mut Rc) {
        let source = match &self.source {
            Source::App => "app",
            Source::Preset(i) => kde::presets().nth(*i).unwrap_or("app"),
            Source::Plasma => "plasma",
            Source::Custom => "custom",
        };
        // Nothing is written until a theme is chosen.
        if *self != Look::load(rc) {
            rc.set("theme", "source", source);
            rc.set("theme", "custom", self.custom.as_ref().map(|t| to_json(t).to_string()).unwrap_or_default());
        }
    }

    /// The colours to use; None for the app's own.
    pub fn theme(&self) -> Option<Theme> {
        match self.source {
            Source::App => None,
            Source::Preset(i) => Some(kde::preset(i)),
            Source::Plasma => kde::current().map(|s| s.theme()),
            Source::Custom => self.custom.clone(),
        }
    }
}

fn told() -> egui::Id {
    egui::Id::unique("system_theme")
}

/// Keeps what the desktop says about its theme. Once the window has a theme of
/// its own ([`set_window_theme`]) that is what it says, on some systems.
pub fn note_system_theme(ctx: &egui::Context) {
    let own = ctx.options(|o| o.theme_preference) != egui::ThemePreference::System;
    if let Some(t) = ctx.input(|i| i.raw.system_theme) {
        ctx.data_mut(|d| {
            if !own || d.get_temp::<egui::Theme>(told()).is_none() {
                d.insert_temp(told(), t);
            }
        });
    }
}

/// The frame of the window goes with what is in it. `None`: with the desktop.
pub fn set_window_theme(ctx: &egui::Context, dark: Option<bool>) {
    ctx.set_theme(match dark {
        None => egui::ThemePreference::System,
        Some(true) => egui::ThemePreference::Dark,
        Some(false) => egui::ThemePreference::Light,
    });
}

/// The title bar of a new window, on Windows: its theme is set before it shows,
/// and it may keep the color of the desktop then, with the text for the other
/// one. Sets the theme again, once, after the window has come up.
pub fn settle_title_bar(ctx: &egui::Context) {
    const AFTER: f64 = 0.3;
    if !cfg!(windows) {
        return;
    }
    let (id, now) = (egui::Id::unique("title_bar_since"), ctx.input(|i| i.time));
    let since: f64 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    if since.is_infinite() {
        return;
    }
    if now - since < AFTER {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(AFTER));
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, f64::INFINITY));
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(match ctx.options(|o| o.theme_preference) {
        egui::ThemePreference::System => egui::SystemTheme::SystemDefault,
        egui::ThemePreference::Dark => egui::SystemTheme::Dark,
        egui::ThemePreference::Light => egui::SystemTheme::Light,
    }));
}

/// Whether the desktop is dark, as far as it says so.
pub fn desktop_is_dark(ctx: &egui::Context) -> Option<bool> {
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::Theme>(told())).or_else(|| ctx.input(|i| i.raw.system_theme)) {
        return Some(t == egui::Theme::Dark);
    }
    if !cfg!(target_os = "linux") || cfg!(test) {
        return None;
    }
    // Neither X11 nor Wayland says it to a window: ask the desktop, once.
    static ASKED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        if kde::session() {
            return kde::current().map(|s| s.dark());
        }
        let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).contains("dark"))
    })
}

pub fn hex_text(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// `#RRGGBB` or `#RGB`, with or without the `#`.
pub fn parse_color(s: &str) -> Option<Color32> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if !s.is_ascii() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(crate::theme::hex(v)),
        3 => Some(crate::theme::hex(((v >> 8) & 15) * 0x11_0000 + ((v >> 4) & 15) * 0x1100 + (v & 15) * 0x11)),
        _ => None,
    }
}

/// The keys of all colours.
pub fn keys() -> impl Iterator<Item = &'static str> {
    PALETTE_KEYS.iter().flat_map(|s| s.1.iter().map(|k| k.0))
}

/// `{"name": …, "light": {"ui": {key: "#RRGGBB"}}, "dark": …}` with the
/// colours that are not the app's own.
pub fn to_json(t: &Theme) -> Value {
    let set = |dark: bool| {
        let (p, base) = (t.palette(dark), Palette::base(dark));
        let ui: Map<String, Value> = keys().filter(|k| p.get(k) != base.get(k)).filter_map(|k| Some((k.to_string(), hex_text(p.get(k)?).into()))).collect();
        json!({ "ui": ui })
    };
    json!({ "name": t.name, "light": set(false), "dark": set(true) })
}

/// Reads a theme file of this app, or a `.colors` file of KDE Plasma.
pub fn import(text: &str) -> Result<Theme, String> {
    // Some editors put a byte order mark at the start.
    let text = text.trim_start_matches('\u{feff}');
    if !text.trim_start().starts_with('{') {
        return kde::Scheme::parse(text).map(|s| s.theme()).ok_or_else(|| "This is neither a theme of BTFViewer nor a KDE Plasma color scheme.".into());
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("Not a theme file: {e}"))?;
    let mut t = Theme { name: v.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Custom").into(), ..Theme::default() };
    let mut found = false;
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let Some(ui) = v.get(name).and_then(|s| s.get("ui")).and_then(Value::as_object) else { continue };
        found = true;
        for (k, c) in ui {
            let c = c.as_str().and_then(parse_color).ok_or_else(|| format!("“{k}” of the {name} colors is not a color like #1E90FF."))?;
            // Colours of other programs and of later versions are left out.
            t.palette_mut(dark).set(k, c);
        }
    }
    found.then_some(t).ok_or_else(|| "The file has no “light” and no “dark” colors.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::hex;

    #[test]
    fn colors_as_text() {
        assert_eq!(parse_color("#1e90FF"), Some(hex(0x1E90FF)));
        assert_eq!(parse_color(" 1af "), Some(hex(0x11AAFF)));
        for bad in ["", "#", "#12", "#12345", "#1234567", "#12345g", "é12345", "+12345"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
        assert_eq!(hex_text(hex(0x0A0B0C)), "#0A0B0C");
    }

    #[test]
    fn theme_files() {
        let mut t = kde::preset(1);
        t.name = "Mine “2”".into();
        assert!(t.dark.set("accent", hex(0x123456)));
        assert!(!t.dark.set("no_such_color", hex(0)));
        assert_eq!(import(&serde_json::to_string_pretty(&to_json(&t)).unwrap()), Ok(t));
        // Only what differs from the app's own colours is written.
        assert_eq!(to_json(&Theme::default()), json!({ "name": "BTFViewer", "light": { "ui": {} }, "dark": { "ui": {} } }));
        let t = import(r##"{"name":" ","dark":{"ui":{"accent":"#fff","from_the_future":"#000000"}}}"##).unwrap();
        assert_eq!((t.name.as_str(), t.dark.accent, t.light), ("Custom", hex(0xFFFFFF), Palette::LIGHT));
        assert!(import(r#"{"light":{"ui":{"accent":"blue"}}}"#).unwrap_err().contains("accent"));
        assert_eq!(import("\u{feff}{\"light\":{\"ui\":{}}}").unwrap().light, Palette::LIGHT, "with a byte order mark");
        assert!(import("{}").is_err() && import("{").is_err() && import("hello").is_err());
    }

    #[test]
    fn the_choice_is_kept() {
        let mut rc = Rc::load();
        assert_eq!(Look::load(&rc), Look::default());
        Look::default().save(&mut rc);
        assert_eq!(rc.get("theme", "source"), "", "nothing chosen, nothing written");
        for look in [
            Look { source: Source::Preset(3), custom: None },
            Look { source: Source::Plasma, custom: Some(kde::preset(2)) },
            Look { source: Source::Custom, custom: Some(kde::preset(4)) },
            Look { source: Source::App, custom: Some(kde::preset(4)) },
        ] {
            look.save(&mut rc);
            assert_eq!(Look::load(&rc), look);
        }
        rc.set("theme", "custom", "{broken");
        rc.set("theme", "source", "custom");
        assert_eq!(Look::load(&rc), Look::default());
    }
}
