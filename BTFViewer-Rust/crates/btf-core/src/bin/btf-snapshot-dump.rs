//! Rust side of the Snapshot Editor parity check: replays the gesture
//! sequences `tools/snapshot_dump.py` recorded on the Python dialog and
//! writes the same per-step state plus canvas / export PNGs.
//!
//!     btf-snapshot-dump PY_DIR/py.json OUT_DIR

use btf_core::snapshot::editor::DragMode;
use btf_core::snapshot::model::{color_name, color_name_argb, inspector_dims, Kind, Shape};
use btf_core::snapshot::pymath::round_int;
use btf_core::snapshot::render::{decode_png, encode_png, render_canvas, render_export, Glyphs};
use btf_core::snapshot::ops::{run_op, Run};
use btf_core::snapshot::{Editor, Eyedrop, Image};
use serde_json::{json, Map, Value};
use std::sync::Arc;

fn shape_json(s: &Shape) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!(s.kind.name()));
    if let Some(c) = s.color {
        m.insert("color".into(), json!(color_name_argb(c)));
    }
    if let Some(w) = s.width {
        m.insert("width".into(), json!(w));
    }
    if let Some(d) = s.dashed {
        m.insert("dashed".into(), json!(d));
    }
    if s.has_line {
        for (k, v) in [("x1", s.x1), ("y1", s.y1), ("x2", s.x2), ("y2", s.y2)] {
            m.insert(k.into(), json!(v));
        }
    }
    m.insert("x".into(), json!(s.x));
    m.insert("y".into(), json!(s.y));
    if s.has_wh {
        m.insert("w".into(), json!(s.w));
        m.insert("h".into(), json!(s.h));
    }
    if let Some(v) = s.strength {
        m.insert("strength".into(), json!(v));
    }
    if let Some(v) = s.n {
        m.insert("n".into(), json!(v));
    }
    if let Some(v) = s.r {
        m.insert("r".into(), json!(v));
    }
    if let Some(v) = &s.text {
        m.insert("text".into(), json!(v));
    }
    if let Some(v) = s.font_size {
        m.insert("font_size".into(), json!(v));
    }
    if let Some(v) = &s.label {
        m.insert("label".into(), json!(v));
    }
    if let Some(v) = s.label_font_size {
        m.insert("label_font_size".into(), json!(v));
    }
    if let Some(v) = s.opacity {
        m.insert("opacity".into(), json!(v));
    }
    Value::Object(m)
}

fn insp_json(ed: &Editor) -> Value {
    let Some(snap) = &ed.insp else {
        return Value::Null;
    };
    let s = &snap.shape;
    let t = s.kind;
    let (px, py) = ed.position_inspector(s, 250, 200);
    let is_text = t == Kind::Text;
    let show_label = t.is_dashable();
    let dashed = s.dashed.unwrap_or(false) || t == Kind::Dash;
    let show_font = is_text || (show_label && s.label_str().is_some());
    let font = if is_text { s.font_size.unwrap_or(ed.font_size) } else { s.label_font_size.unwrap_or(ed.font_size) };
    let some_if = |c: bool, v: Value| if c { v } else { Value::Null };
    json!({
        "title": t.label(),
        "dims": inspector_dims(s),
        "pos": [px, py],
        "color": t != Kind::Blur,
        "recent": some_if(!snap.recent.is_empty() && t != Kind::Blur, json!(snap.recent)),
        "stroke": some_if(t.is_stroke(), json!(s.width.unwrap_or(3).clamp(1, 20))),
        "strength": some_if(t == Kind::Blur, json!(s.strength.unwrap_or(4).clamp(1, 10))),
        "opacity": some_if(t != Kind::Blur, json!(round_int(s.opacity.unwrap_or(1.0) * 100.0).clamp(10, 100))),
        "dash": some_if(t.is_dashable(), json!([!dashed, dashed])),
        "text": some_if(is_text || show_label, json!([
            if is_text { "Text" } else { "Label" },
            if is_text { s.text.clone().unwrap_or_default() } else { s.label.clone().unwrap_or_default() }
        ])),
        "font": some_if(show_font, json!(font.clamp(10, 72))),
    })
}

fn state(ed: &Editor, r: &Run) -> Value {
    json!({
        "shapes": ed.shapes.iter().map(shape_json).collect::<Vec<_>>(),
        "drawing": ed.drawing.as_ref().map(shape_json),
        "crop": ed.crop.as_ref().map(|c| json!({"x": c.x, "y": c.y, "w": c.w, "h": c.h})),
        "selected": ed.selected,
        "tool": ed.tool.name(),
        "color": color_name(ed.color),
        "line_width": ed.line_width,
        "dashed": ed.dashed,
        "font_size": ed.font_size,
        "recent": ed.recent_colors,
        "hist_idx": ed.hist_idx(),
        "hist_len": ed.history_len(),
        "timer": ed.timer_active(),
        "undo": ed.undo_enabled,
        "redo": ed.redo_enabled,
        "drag_mode": match ed.drag_mode { DragMode::None => "none", DragMode::Move => "move", DragMode::Handle => "handle" },
        "space": ed.space_down,
        "eyedrop": ed.eyedrop.map(|e| if e == Eyedrop::Default { "default" } else { "shape" }),
        "cursor": format!("{:?}", ed.cursor),
        "text_edit": ed.text_edit.as_ref().filter(|_| !r.closed).map(|t| json!({
            "shape_idx": t.shape_idx, "img_x": t.img_x, "img_y": t.img_y, "text": t.text,
            "geom": [t.geom.0, t.geom.1, t.geom.2, t.geom.3],
        })),
        "insp": if r.closed { Value::Null } else { insp_json(ed) },
        "zoom": ed.zoom,
        "scale": ed.scale,
        "disp": [ed.disp_w, ed.disp_h],
        "crop_chip": if r.closed { None } else { ed.crop_chip_text() },
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--prims" {
        // btf-snapshot-dump --prims SPEC.json OUT_DIR (cases: [{w,h,scale,items}])
        let spec: Value = serde_json::from_slice(&std::fs::read(&args[2]).expect("spec")).expect("json");
        for (i, c) in spec["cases"].as_array().unwrap().iter().enumerate() {
            let im = btf_core::snapshot::render::render_prims(&c["items"], c["w"].as_u64().unwrap() as u32, c["h"].as_u64().unwrap() as u32, c["scale"].as_f64().unwrap_or(1.0));
            std::fs::write(std::path::Path::new(&args[3]).join(format!("rs-prim-{i}.png")), encode_png(&im, 1.0).unwrap()).unwrap();
        }
        return;
    }
    if args.len() < 3 {
        eprintln!("usage: btf-snapshot-dump PY_DIR/py.json OUT_DIR");
        std::process::exit(2);
    }
    let py: Value = serde_json::from_slice(&std::fs::read(&args[1]).expect("read py.json")).expect("parse");
    let out_dir = std::path::Path::new(&args[2]);
    std::fs::create_dir_all(out_dir).expect("out dir");
    let glyphs = Glyphs::system_bold();
    let mut cache: std::collections::HashMap<String, Arc<Image>> = Default::default();
    let mut out_cases = Vec::new();
    for case in py["cases"].as_array().expect("cases") {
        let label = case["label"].as_str().unwrap();
        let path = case["image_path"].as_str().unwrap().to_string();
        let img = cache
            .entry(path.clone())
            .or_insert_with(|| Arc::new(decode_png(&std::fs::read(&path).expect("image")).expect("png")))
            .clone();
        let mut ed = Editor::new(img, (4000.0, 4000.0));
        ed.set_fit_scale(case["fit"].as_f64().unwrap());
        let mut r = Run { panning: false, shortcuts: false, closed: false };
        let mut states = Vec::new();
        for op in case["ops"].as_array().unwrap() {
            run_op(&mut ed, &mut r, op);
            states.push(state(&ed, &r));
            if r.closed {
                break;
            }
        }
        let final_state = state(&ed, &r);
        let dpr = case["dpr"].as_f64().unwrap_or(1.0);
        let (cw, ch) = ((ed.disp_w as f64 * dpr).round() as u32, (ed.disp_h as f64 * dpr).round() as u32);
        if let Some(pm) = render_canvas(&ed, glyphs.as_ref(), dpr, (0, 0, cw, ch)) {
            let px: Vec<u8> = pm.pixels().iter().flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            }).collect();
            let im = Image { w: cw, h: ch, px };
            std::fs::write(out_dir.join(format!("rs-{label}-canvas.png")), encode_png(&im, 1.0).unwrap()).unwrap();
        }
        let ex = render_export(&mut ed, glyphs.as_ref());
        std::fs::write(out_dir.join(format!("rs-{label}-export.png")), encode_png(&ex, 1.0).unwrap()).unwrap();
        out_cases.push(json!({"label": label, "states": states, "final": final_state}));
    }
    std::fs::write(out_dir.join("rs.json"), serde_json::to_vec(&json!({"cases": out_cases})).unwrap()).unwrap();
    println!("{} cases → {}", out_cases.len(), out_dir.display());
}
