//! `svg2png IN.svg OUT.png [scale [clear]]` — rasterise an exported SVG for the
//! visual checks (system fonts, white page), or an icon (`clear`: no page).
use resvg::{tiny_skia, usvg};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let scale: f32 = a.get(3).map_or(1.0, |s| s.parse().expect("scale"));
    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_data(&std::fs::read(&a[1]).expect("read"), &opt).expect("parse svg");
    // Size in viewBox units, whatever width/height say.
    let vb: Vec<f32> = {
        let s = std::fs::read_to_string(&a[1]).unwrap();
        let i = s.find("viewBox=\"").expect("viewBox") + 9;
        s[i..].split('"').next().unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect()
    };
    let (w, h) = ((vb[2] * scale) as u32, (vb[3] * scale) as u32);
    let mut pm = tiny_skia::Pixmap::new(w, h).expect("size");
    if a.get(4).is_none_or(|s| s != "clear") {
        pm.fill(tiny_skia::Color::WHITE);
    }
    let k = w as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pm.as_mut());
    pm.save_png(&a[2]).expect("write");
}
