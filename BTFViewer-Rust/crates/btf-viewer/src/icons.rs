//! SVG icons rendered through egui_extras' resvg loader, built from the exact
//! path data of the Qt app (`config._IC_*` and `config._RG_*`).

use crate::icons_gen as g;
use egui::{Color32, Image, ImageSource, Vec2};

pub use g::*;

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// The elements of a 16-viewBox icon.
pub fn markup(data: &str, color: Color32) -> String {
    if data.trim_start().starts_with('<') {
        data.to_string()
    } else {
        format!(r#"<path fill="{}" fill-rule="evenodd" d="{}"/>"#, hex(color), data)
    }
}

/// `_svg_icon`: 16-viewBox filled path (or raw markup when it starts with `<`).
pub fn ic(name: &'static str, data: &'static str, color: Color32, size: f32) -> Image<'static> {
    let body = markup(data, color);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 16 16" fill="{c}" color="{c}">{body}</svg>"#,
        c = hex(color)
    );
    let uri = format!("bytes://ic/{name}/{}.svg", &hex(color)[1..]);
    let image = Image::new(ImageSource::Bytes {
        uri: uri.clone().into(),
        bytes: svg.into_bytes().into(),
    })
    .fit_to_exact_size(Vec2::splat(size));
    USED.with_borrow_mut(|used| {
        used.entry(uri).or_insert_with(|| (image.clone(), body));
    });
    image
}

thread_local! {
    /// The icons shown so far, with their elements.
    static USED: std::cell::RefCell<std::collections::HashMap<String, (Image<'static>, String)>> = Default::default();
}

/// The elements of the icon that `r` shows.
pub fn markup_of(ctx: &egui::Context, r: &egui::epaint::RectShape) -> Option<String> {
    let shown = r.brush.as_ref()?.fill_texture_id;
    USED.with_borrow(|used| {
        let is = |(image, _): &&(Image, String)| image.load_for_size(ctx, r.rect.size()).is_ok_and(|p| p.texture_id() == Some(shown));
        used.values().find(is).map(|(_, body)| body.clone())
    })
}

/// `_rail_glyph_icon`: 24-viewBox stroke glyph (stroke-width 1.8, round caps/joins).
pub fn rg(
    name: &'static str,
    data: &'static str,
    color: Color32,
    size: f32,
    opacity: f32,
) -> Image<'static> {
    let op = if opacity >= 1.0 {
        String::new()
    } else {
        format!(r#" opacity="{opacity}""#)
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72" viewBox="0 0 24 24"><g fill="none" stroke="{}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"{op}>{data}</g></svg>"#,
        hex(color)
    );
    let uri = format!("bytes://rg/{name}/{}/{opacity}.svg", &hex(color)[1..]);
    Image::new(ImageSource::Bytes {
        uri: uri.into(),
        bytes: svg.into_bytes().into(),
    })
    .fit_to_exact_size(Vec2::splat(size))
}

/// The built-in app icon (`config._APP_ICON_SVG` description) as RGBA for the window icon.
pub const APP_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72" viewBox="0 0 72 72">
<rect width="72" height="72" rx="14" fill="#1C3A6E"/>
<rect x="10" y="16" width="30" height="7" rx="3.5" fill="#5B9BD5"/>
<rect x="16" y="27" width="24" height="7" rx="3.5" fill="#7EC8E3"/>
<rect x="10" y="38" width="37" height="7" rx="3.5" fill="#5B9BD5"/>
<rect x="20" y="49" width="20" height="7" rx="3.5" fill="#7EC8E3"/>
<rect x="47" y="12" width="2.5" height="48" fill="#FFC107"/>
<polygon points="43,12 54,12 48.5,19" fill="#FFC107"/>
<circle cx="53" cy="48" r="8" fill="#12263f" stroke="#FFC107" stroke-width="1.5"/>
<polygon points="53,45 50,51 56,51" fill="none" stroke="#FFC107" stroke-width="1"/>
<circle cx="53" cy="45" r="1.4" fill="#FFC107"/>
<circle cx="50" cy="51" r="1.4" fill="#7EC8E3"/>
<circle cx="56" cy="51" r="1.4" fill="#5B9BD5"/>
</svg>"##;
