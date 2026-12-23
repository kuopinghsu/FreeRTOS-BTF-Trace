//! The colour schemes of KDE Plasma: reads `.colors` files and `kdeglobals`,
//! and makes a palette of this app out of one.

use crate::theme::{contrast, luminance, mix, readable_on, text_on, Palette, Theme};
use egui::Color32;
use std::collections::HashMap;
use std::path::PathBuf;

/// The colours of schemes that come with KDE Plasma (Breeze, Oxygen, Zion),
/// as far as they are used here.
const SCHEMES: [&str; 8] = [
    r"[General]
Name=Breeze Light
[Colors:Window]
BackgroundNormal=239,240,241
ForegroundNormal=35,38,41
ForegroundInactive=112,125,138
[Colors:Header]
BackgroundNormal=239,240,241
[Colors:View]
BackgroundNormal=255,255,255
BackgroundAlternate=247,247,247
ForegroundNormal=35,38,41
ForegroundLink=41,128,185
DecorationFocus=61,174,233
DecorationHover=61,174,233
ForegroundPositive=39,174,96
ForegroundNeutral=246,116,0
ForegroundNegative=218,68,83
[Colors:Button]
BackgroundNormal=252,252,252
[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=255,255,255
",
    r"[General]
Name=Breeze Dark
[Colors:Window]
BackgroundNormal=32,35,38
ForegroundNormal=252,252,252
ForegroundInactive=161,169,177
[Colors:Header]
BackgroundNormal=32,35,38
[Colors:View]
BackgroundNormal=20,22,24
BackgroundAlternate=29,31,34
ForegroundNormal=252,252,252
ForegroundLink=29,153,243
DecorationFocus=61,174,233
DecorationHover=61,174,233
ForegroundPositive=39,174,96
ForegroundNeutral=246,116,0
ForegroundNegative=218,68,83
[Colors:Button]
BackgroundNormal=41,44,48
[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=252,252,252
",
    r"[General]
Name=Breeze Classic
[Colors:Window]
BackgroundNormal=239,240,241
ForegroundNormal=35,38,39
ForegroundInactive=127,140,141
[Colors:View]
BackgroundNormal=252,252,252
BackgroundAlternate=239,240,241
ForegroundNormal=35,38,39
ForegroundLink=41,128,185
DecorationFocus=61,174,233
DecorationHover=147,206,233
ForegroundPositive=39,174,96
ForegroundNeutral=246,116,0
ForegroundNegative=218,68,83
[Colors:Button]
BackgroundNormal=239,240,241
[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=252,252,252
",
    r"[General]
Name=Oxygen
[Colors:Window]
BackgroundNormal=214,210,208
ForegroundNormal=34,31,30
ForegroundInactive=137,136,135
[Colors:View]
BackgroundNormal=255,255,255
BackgroundAlternate=248,247,246
ForegroundNormal=31,28,27
ForegroundLink=0,87,174
DecorationFocus=58,167,221
DecorationHover=110,214,255
ForegroundPositive=0,110,40
ForegroundNeutral=176,128,0
ForegroundNegative=191,3,3
[Colors:Button]
BackgroundNormal=223,220,217
[Colors:Selection]
BackgroundNormal=67,172,232
ForegroundNormal=255,255,255
",
    r"[General]
Name=Oxygen Cold
[Colors:Window]
BackgroundNormal=224,223,222
ForegroundNormal=20,19,18
ForegroundInactive=136,135,134
[Colors:View]
BackgroundNormal=255,255,255
BackgroundAlternate=248,247,246
ForegroundNormal=20,19,18
ForegroundLink=0,87,174
DecorationFocus=43,116,199
DecorationHover=119,183,255
ForegroundPositive=0,110,40
ForegroundNeutral=176,128,0
ForegroundNegative=191,3,3
[Colors:Button]
BackgroundNormal=232,231,230
[Colors:Selection]
BackgroundNormal=65,139,212
ForegroundNormal=255,255,255
",
    r"[General]
Name=Oxygen Dark
[Colors:Window]
BackgroundNormal=38,36,35
ForegroundNormal=255,232,223
ForegroundInactive=137,136,135
[Colors:View]
BackgroundNormal=30,29,29
BackgroundAlternate=33,31,30
ForegroundNormal=255,230,222
ForegroundLink=0,87,174
DecorationFocus=240,213,194
DecorationHover=255,229,208
ForegroundPositive=0,110,40
ForegroundNeutral=176,128,0
ForegroundNegative=191,3,3
[Colors:Button]
BackgroundNormal=57,53,50
[Colors:Selection]
BackgroundNormal=247,159,82
ForegroundNormal=38,36,35
",
    r"[General]
Name=Zion
[Colors:Window]
BackgroundNormal=252,252,252
ForegroundNormal=0,0,0
ForegroundInactive=112,112,112
[Colors:View]
BackgroundNormal=255,255,255
BackgroundAlternate=252,252,252
ForegroundNormal=0,0,0
ForegroundLink=0,0,192
DecorationFocus=128,128,128
DecorationHover=0,0,0
ForegroundPositive=0,96,0
ForegroundNeutral=112,96,0
ForegroundNegative=128,0,0
[Colors:Button]
BackgroundNormal=255,255,255
[Colors:Selection]
BackgroundNormal=176,192,255
ForegroundNormal=0,0,0
",
    r"[General]
Name=Zion (Reversed)
[Colors:Window]
BackgroundNormal=16,16,16
ForegroundNormal=255,255,255
ForegroundInactive=160,160,160
[Colors:View]
BackgroundNormal=0,0,0
BackgroundAlternate=12,12,12
ForegroundNormal=255,255,255
ForegroundLink=128,181,255
DecorationFocus=192,192,192
DecorationHover=255,255,255
ForegroundPositive=128,255,128
ForegroundNeutral=255,212,128
ForegroundNegative=255,128,172
[Colors:Button]
BackgroundNormal=0,0,0
[Colors:Selection]
BackgroundNormal=0,49,110
ForegroundNormal=255,255,255
",
];

/// (name, its light scheme, its dark scheme), as numbers of [`SCHEMES`].
const PRESETS: [(&str, usize, usize); 5] = [("Breeze", 0, 1), ("Breeze Classic", 2, 1), ("Oxygen", 3, 5), ("Oxygen Cold", 4, 5), ("Zion", 6, 7)];

/// A colour scheme of Plasma.
#[derive(Clone, Debug)]
pub struct Scheme {
    pub name: String,
    /// By group (`Window`, `View`, …) and key.
    colors: HashMap<(String, String), Color32>,
    /// How much a frame stands out from what is around it.
    frame_contrast: f32,
}

/// `r,g,b`, `r,g,b,a` or `#rrggbb`.
fn color(s: &str) -> Option<Color32> {
    let s = s.trim();
    if s.starts_with('#') {
        return crate::themes::parse_color(s);
    }
    let v: Vec<u8> = s.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    matches!(v.len(), 3 | 4).then(|| Color32::from_rgb(v[0], v[1], v[2]))
}

impl Scheme {
    /// Reads a `.colors` file or `kdeglobals`; None without the colours that
    /// a window needs.
    pub fn parse(text: &str) -> Option<Scheme> {
        let mut s = Scheme { name: String::new(), colors: HashMap::new(), frame_contrast: 0.2 };
        let mut group = String::new();
        let mut fallbacks = vec![];
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.starts_with('[') {
                // `[Colors:Header][Inactive]` is for windows in the back.
                group = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')).unwrap_or_default().to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=').filter(|_| !line.starts_with('#')) else { continue };
            // `Key[$e]`, `Key[de]`: the plain key goes first.
            let (key, plain) = match k.trim().split_once('[') {
                Some((key, _)) => (key.trim(), false),
                None => (k.trim(), true),
            };
            match (group.as_str(), key) {
                ("General", "Name") if plain => s.name = v.trim().to_string(),
                ("General", "ColorScheme") if plain && s.name.is_empty() => s.name = v.trim().to_string(),
                ("KDE", "frameContrast") => s.frame_contrast = v.trim().parse().ok().filter(|x: &f32| (0.0..=1.0).contains(x)).unwrap_or(0.2),
                _ => {
                    let Some(g) = group.strip_prefix("Colors:").filter(|g| !g.contains(']')) else { continue };
                    let Some(c) = color(v) else { continue };
                    let at = (g.to_string(), key.to_string());
                    if plain {
                        s.colors.insert(at, c);
                    } else {
                        fallbacks.push((at, c));
                    }
                }
            }
        }
        for (at, c) in fallbacks {
            s.colors.entry(at).or_insert(c);
        }
        let needed = [("Window", "BackgroundNormal"), ("Window", "ForegroundNormal"), ("View", "BackgroundNormal")];
        needed.iter().all(|(g, k)| s.get(g, k).is_some()).then_some(s)
    }

    fn get(&self, group: &str, key: &str) -> Option<Color32> {
        self.colors.get(&(group.to_string(), key.to_string())).copied()
    }

    /// Light text on dark windows.
    pub fn dark(&self) -> bool {
        let of = |k| self.get("Window", k).map_or(0.0, luminance);
        of("BackgroundNormal") < of("ForegroundNormal")
    }

    /// The colours of the app in this scheme. What a scheme does not say
    /// follows from what it says; text always reads on what is behind it.
    pub fn palette(&self) -> Palette {
        let base = Palette::base(self.dark());
        let or = |g: &str, k: &str, c: Color32| self.get(g, k).unwrap_or(c);
        let window = or("Window", "BackgroundNormal", base.window);
        let text = readable_on(window, or("Window", "ForegroundNormal", base.text), 4.5);
        let view = or("View", "BackgroundNormal", base.view);
        let view_text = readable_on(view, or("View", "ForegroundNormal", text), 4.5);
        let bar = Some(or("Header", "BackgroundNormal", window)).filter(|b| contrast(*b, text) >= 4.5).unwrap_or(window);
        let view_alt = Some(or("View", "BackgroundAlternate", view)).filter(|c| *c != view).unwrap_or(mix(view, view_text, 0.03));
        let control = or("Button", "BackgroundNormal", mix(window, view, 0.5));
        let glow = or("View", "DecorationHover", or("View", "DecorationFocus", base.focus));
        let accent = or("Selection", "BackgroundNormal", base.accent);
        let selected = mix(view, accent, 0.38);
        let raised = mix(window, view, if self.dark() { 0.3 } else { 0.7 });
        // Links and captions are on windows, bars, lists and selected rows alike.
        let everywhere = |ink: Color32, min: f32| [window, view, raised, bar].iter().fold(ink, |c, bg| readable_on(*bg, c, min));
        let status = |k: &str, c: Color32| everywhere(or("View", k, c), 4.5);
        let link = everywhere(or("View", "ForegroundLink", accent), 4.5);
        Palette {
            window,
            bar,
            view,
            view_alt,
            raised,
            border: mix(window, text, self.frame_contrast * 0.75),
            border_strong: mix(window, text, (self.frame_contrast * 1.5).min(1.0)),
            control,
            hover: mix(window, glow, 0.18),
            pressed: mix(window, glow, 0.34),
            selected,
            accent,
            on_accent: Some(or("Selection", "ForegroundNormal", base.on_accent)).filter(|c| contrast(*c, accent) >= 3.0).unwrap_or(text_on(accent)),
            focus: or("View", "DecorationFocus", accent),
            text: [view, raised, bar, control, selected].iter().fold(text, |c, bg| readable_on(*bg, c, 4.5)),
            dim: everywhere(or("Window", "ForegroundInactive", mix(text, window, 0.35)), 4.0),
            disabled: mix(text, window, 0.6),
            link,
            success: status("ForegroundPositive", base.success),
            warning: status("ForegroundNeutral", base.warning),
            danger: status("ForegroundNegative", base.danger),
            tl_ruler: bar,
            tl_labels: window,
            tl_row: view,
            tl_row_alt: view_alt,
            tl_grid: mix(view, view_text, 0.13),
            tl_text: readable_on(window, view_text, 4.5),
            tl_sti: mix(view, link, 0.07),
            tl_core: mix(view, accent, 0.15),
        }
    }

    /// A theme of this scheme, with Breeze for the other appearance.
    pub fn theme(&self) -> Theme {
        let mut t = preset(0);
        t.name = if self.name.is_empty() { "KDE Plasma".into() } else { self.name.clone() };
        *t.palette_mut(self.dark()) = self.palette();
        t
    }
}

fn scheme(i: usize) -> Scheme {
    Scheme::parse(SCHEMES[i]).expect("a scheme of the app can be read")
}

pub fn presets() -> impl Iterator<Item = &'static str> {
    PRESETS.iter().map(|p| p.0)
}

pub fn preset(i: usize) -> Theme {
    let (name, light, dark) = PRESETS[i];
    Theme { name: name.into(), light: scheme(light).palette(), dark: scheme(dark).palette() }
}

/// Whether this is a Plasma desktop.
pub fn session() -> bool {
    cfg!(target_os = "linux") && !cfg!(test) && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == "KDE"))
}

/// The scheme Plasma uses on this computer; None on other desktops.
pub fn current() -> Option<Scheme> {
    if !session() {
        return None;
    }
    let files = dirs("XDG_CONFIG_HOME", ".config", "XDG_CONFIG_DIRS", &["/etc/xdg"]);
    let files = files.iter().filter_map(|d| std::fs::read_to_string(d.join("kdeglobals")).ok());
    let schemes = dirs("XDG_DATA_HOME", ".local/share", "XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"]);
    Some(in_use(files, |name| {
        let read = |d: &PathBuf| Scheme::parse(&std::fs::read_to_string(d.join("color-schemes").join(format!("{name}.colors"))).ok()?);
        schemes.iter().find_map(read)
    }))
}

/// The scheme that `files` choose, the first of which counts most. They hold
/// its colours or just its name, for which `find` looks. Breeze is what Plasma
/// takes when none is chosen.
fn in_use(files: impl Iterator<Item = String>, find: impl Fn(&str) -> Option<Scheme>) -> Scheme {
    for text in files {
        if let Some(s) = Scheme::parse(&text) {
            return s;
        }
        let Some(name) = chosen(&text) else { continue };
        // It is the name of a file, not a path.
        let file = Some(name).filter(|n| !n.contains(['/', '\\'])).and_then(&find);
        let own = || (0..SCHEMES.len()).map(scheme).find(|s| s.name.replace(' ', "") == name.replace(' ', ""));
        if let Some(s) = file.or_else(own) {
            return s;
        }
    }
    scheme(0)
}

/// The name of the scheme that a `kdeglobals` chooses.
fn chosen(text: &str) -> Option<&str> {
    let mut general = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            general = line == "[General]";
        } else if let Some((_, v)) = line.split_once('=').filter(|(k, _)| general && k.split('[').next().unwrap_or_default().trim() == "ColorScheme") {
            return Some(v.trim()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// The user's folder of a kind, then those of the system.
fn dirs(own: &str, in_home: &str, system: &str, usual: &[&str]) -> Vec<PathBuf> {
    let own = std::env::var_os(own).map(PathBuf::from).filter(|p| p.is_absolute());
    let own = own.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(in_home)));
    let mut out: Vec<PathBuf> = own.into_iter().collect();
    match std::env::var_os(system).filter(|d| !d.is_empty()) {
        Some(d) => out.extend(std::env::split_paths(&d)),
        None => out.extend(usual.iter().map(PathBuf::from)),
    }
    out
}

/// The names and files of the schemes installed on this computer.
pub fn installed() -> Vec<(String, PathBuf)> {
    if !cfg!(target_os = "linux") || cfg!(test) {
        return vec![];
    }
    let mut out: Vec<(String, PathBuf)> = vec![];
    for dir in dirs("XDG_DATA_HOME", ".local/share", "XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"]) {
        for e in std::fs::read_dir(dir.join("color-schemes")).into_iter().flatten().flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "colors") {
                continue;
            }
            let Some(s) = std::fs::read_to_string(&path).ok().and_then(|t| Scheme::parse(&t)) else { continue };
            let name = if s.name.is_empty() { path.file_stem().unwrap_or_default().to_string_lossy().into_owned() } else { s.name };
            // One's own come first, and hide those of the system.
            if out.iter().all(|o| o.0 != name) {
                out.push((name, path));
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Tokens;

    #[test]
    fn reads_a_scheme() {
        let s = Scheme::parse(
            "[ColorEffects:Disabled]\nColor=1,2,3\n[Colors:Window]\nBackgroundNormal=10,20,30\nForegroundNormal[$e]=1,1,1\nForegroundNormal=250,251,252,255\n\
             [Colors:Window][Inactive]\nBackgroundNormal=200,200,200\n[Colors:View]\nBackgroundNormal=#0a0b0c\nForegroundLink[$i]=80,160,240\nDecorationFocus=nonsense\n\
             [General]\nColorScheme=Mine\nName[de]=Meins\n[KDE]\nframeContrast=0.4\n",
        )
        .unwrap();
        assert_eq!((s.name.as_str(), s.dark(), s.frame_contrast), ("Mine", true, 0.4));
        assert_eq!(s.get("Window", "BackgroundNormal"), Some(Color32::from_rgb(10, 20, 30)));
        assert_eq!(s.get("Window", "ForegroundNormal"), Some(Color32::from_rgb(250, 251, 252)));
        assert_eq!(s.get("View", "BackgroundNormal"), Some(crate::theme::hex(0x0A0B0C)));
        assert_eq!(s.get("View", "ForegroundLink"), Some(Color32::from_rgb(80, 160, 240)));
        assert_eq!(s.get("View", "DecorationFocus"), None);
        assert_eq!(s.theme().dark.window, Color32::from_rgb(10, 20, 30));
        assert_eq!(s.theme().light, preset(0).light);
        assert!(Scheme::parse("").is_none());
        assert!(Scheme::parse("[Colors:Window]\nBackgroundNormal=1,2,3\n").is_none());
    }

    #[test]
    fn finds_the_scheme_in_use() {
        let colors = "[General]\nColorScheme=Mine\n[Colors:Window]\nBackgroundNormal=1,2,3\nForegroundNormal=250,250,250\n[Colors:View]\nBackgroundNormal=1,1,1\n";
        let named = |n: &str| format!("[KDE]\nColorScheme=No\n[General]\nColorScheme={n}\n");
        let find = |n: &str| (n == "Installed").then(|| Scheme { name: "From a file".into(), ..scheme(3) });
        for (files, name) in [
            (vec![], "Breeze Light"),
            (vec!["[General]\nfont=x\n".to_string()], "Breeze Light"),
            (vec![named("BreezeDark")], "Breeze Dark"),
            (vec![named("Installed"), named("BreezeDark")], "From a file"),
            (vec![named("Gone"), named("BreezeDark")], "Breeze Dark"),
            (vec![named("../Installed")], "Breeze Light"),
            (vec!["[KDE]\n".to_string(), colors.to_string()], "Mine"),
            (vec![colors.to_string(), named("BreezeDark")], "Mine"),
        ] {
            assert_eq!(in_use(files.clone().into_iter(), find).name, name, "{files:?}");
        }
    }

    /// Text reads on everything it is drawn on, in every theme of the app.
    #[test]
    fn all_themes_read_well() {
        let mut themes = vec![Theme::default()];
        themes.extend((0..PRESETS.len()).map(preset));
        for t in &themes {
            assert!(luminance(t.light.window) > luminance(t.light.text), "{}", t.name);
            assert!(luminance(t.dark.window) < luminance(t.dark.text), "{}", t.name);
            for (dark, p) in [(false, &t.light), (true, &t.dark)] {
                let k = Tokens::new(p, dark);
                let on = |what: &str, ink: Color32, bg: Color32, min: f32| {
                    let c = contrast(ink, bg);
                    assert!(c >= min, "{} {}: {what} {c:.2} < {min}", t.name, if dark { "dark" } else { "light" });
                };
                for (what, bg) in [("window", p.window), ("bar", p.bar), ("view", p.view), ("raised", p.raised)] {
                    on(&format!("text on {what}"), p.text, bg, 4.5);
                    on(&format!("dim on {what}"), p.dim, bg, 3.9);
                    on(&format!("link on {what}"), p.link, bg, 4.4);
                    for (s, c) in [("success", p.success), ("warning", p.warning), ("danger", p.danger)] {
                        on(&format!("{s} on {what}"), c, bg, 4.4);
                    }
                }
                on("text on selected", k.on_selected, p.selected, 4.5);
                on("text on a button", p.text, p.control, 4.5);
                on("text under the pointer", p.text, p.hover, 4.5);
                on("accent", p.on_accent, p.accent, 3.0);
                on("timeline", p.tl_text, p.tl_labels, 4.5);
            }
        }
    }
}
