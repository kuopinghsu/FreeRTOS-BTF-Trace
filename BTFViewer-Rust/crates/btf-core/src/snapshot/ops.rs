//! Gesture / slot replay shared by `btf-snapshot-dump` and the viewer's
//! `BTF_VIEWER_TEST_SNAPSHOT_OPS` hook: one op = one canvas event or one
//! dialog slot, in the format `tools/snapshot_dump.py` records.

use super::model::{parse_color, Tool};
use super::{Editor, Key, Press, Prop};
use serde_json::Value;

pub fn key_of(name: &str) -> Key {
    match name {
        "Escape" => Key::Escape,
        "Question" => Key::Question,
        "Space" => Key::Space,
        "Delete" => Key::Delete,
        "Backspace" => Key::Backspace,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "BracketLeft" => Key::BracketLeft,
        "BracketRight" => Key::BracketRight,
        d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => Key::Digit(d.as_bytes()[0] - b'0'),
        c => Key::Letter(c.chars().next().unwrap_or(' ')),
    }
}

#[derive(Default)]
pub struct Run {
    /// Where the pan began, and whether it is a click so far.
    pub pan: Option<(f64, f64, bool)>,
    pub shortcuts: bool,
    /// Escape closed the dialog (`reject()`): its child widgets are hidden.
    pub closed: bool,
}

pub fn run_op(ed: &mut Editor, r: &mut Run, op: &Value) {
    let f = |k: &str| op.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let b = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
    let s = |k: &str| op.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    ed.can_pan = b("can_pan");
    let pan = |p: Press| (p != Press::Done).then(|| (f("x").round(), f("y").round(), p == Press::PanOrClick));
    match op["op"].as_str().unwrap_or("") {
        "tool" => ed.select_tool(Tool::from_name(&s("t")).expect("tool")),
        "press" => r.pan = pan(ed.mouse_press(f("x"), f("y"), b("ctrl"))),
        "move" => match &mut r.pan {
            Some((x, y, click)) => *click &= (f("x").round() - *x).hypot(f("y").round() - *y) < 3.0,
            None => ed.mouse_move(f("x"), f("y"), b("shift")),
        },
        "release" => match r.pan.take() {
            Some((_, _, click)) => ed.end_pan(click),
            None => ed.mouse_release(f("x"), f("y"), b("shift")),
        },
        "dbl" => r.pan = pan(ed.double_click(f("x"), f("y"))),
        "ctx" => ed.context_click(f("x").trunc(), f("y").trunc()),
        "key" => {
            let o = ed.handle_key(key_of(&s("k")), b("shift"), b("ctrl"), b("alt"), b("repeat"), false, r.shortcuts);
            if o.close_dialog {
                // reject(): the hidden QLineEdit no longer counts as editing
                r.closed = true;
                ed.text_edit = None;
            }
            if o.close_shortcuts {
                r.shortcuts = false;
            }
            if o.toggle_shortcuts {
                r.shortcuts = !r.shortcuts;
            }
        }
        "keyup_space" => ed.space_released(),
        "text" => {
            if let Some(te) = ed.text_edit.as_mut() {
                te.text = s("s");
            }
        }
        "commit" => ed.commit_text_edit(),
        "cancel" => ed.cancel_text_edit(),
        "prop" => {
            let v = &op["v"];
            let p = match s("k").as_str() {
                "color" => Prop::Color(parse_color(v.as_str().unwrap()).unwrap()),
                "width" => Prop::Width(v.as_i64().unwrap()),
                "dashed" => Prop::Dashed(v.as_bool().unwrap()),
                "strength" => Prop::Strength(v.as_i64().unwrap()),
                _ => Prop::Opacity(v.as_f64().unwrap()),
            };
            ed.set_shape_prop(p);
        }
        "insp_text" => ed.inspector_text(&s("s")),
        "font" => ed.set_font_size(op["v"].as_i64().unwrap()),
        "badge" => ed.set_badge_size(op["v"].as_i64().unwrap()),
        "width" => ed.set_default_width(op["v"].as_i64().unwrap()),
        "dash" => ed.set_dashed(b("v")),
        "set_color" => ed.set_color(parse_color(&s("hex")).unwrap()),
        "default_color" => ed.apply_default_color(parse_color(&s("hex")).unwrap()),
        "eyedrop" => ed.set_eyedrop(b("v")),
        "z" => ed.z_selected(&s("d")),
        "dup" => ed.duplicate_selected(),
        "delete" => ed.delete_selected(),
        "undo" => ed.undo(),
        "redo" => ed.redo(),
        "clear" => ed.clear_all(),
        "clear_crop" => ed.clear_crop(),
        "timer" => ed.fire_timer(),
        "zoom_by" | "zoom_at" => ed.zoom_by(f("f")),
        "zoom_actual" => ed.zoom_actual(),
        "zoom_fit" => ed.set_zoom(1.0),
        other => panic!("unknown op {other}"),
    }
}
