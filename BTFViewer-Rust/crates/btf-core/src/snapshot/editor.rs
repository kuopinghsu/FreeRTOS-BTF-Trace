//! The editing state machine of `SnapshotEditorDialog` + `_AnnotationCanvas`:
//! mouse gestures, keyboard shortcuts, undo history, crop, the inline text
//! editor and zoom. The UI layer owns the widgets; everything that changes
//! the document lives here, method for method like the Python dialog.

use super::model::*;
use super::pymath::{hypot, trunc};
use std::sync::Arc;

pub const HISTORY_LIMIT: usize = 100;
/// `_schedule_history` default delay (ms) — the nudge / property coalescing timer.
pub const HISTORY_DELAY_MS: f64 = 350.0;

/// The captured image: straight RGBA, row major.
#[derive(Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Image {
    pub fn pixel(&self, x: u32, y: u32) -> Rgba {
        let i = ((y * self.w + x) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone)]
struct Snap {
    shapes: Vec<Shape>,
    crop: Option<Crop>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragMode {
    None,
    Move,
    Handle,
}

/// Where an armed eyedropper's colour goes (`_eyedrop_cb`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eyedrop {
    /// toolbar "Pick from image…" → `_apply_default_color`
    Default,
    /// inspector eyedropper → `_set_shape_prop('color', …)`
    Shape,
}

/// The canvas cursor (`setCursor` calls, mirrored where Python makes them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Cross,
    IBeam,
    SizeAll,
    SizeFDiag,
    SizeBDiag,
    SizeVer,
    SizeHor,
    OpenHand,
    ClosedHand,
}

/// The inline `QLineEdit` (`_text_input`) while it is shown.
#[derive(Clone, Debug)]
pub struct TextEdit {
    pub shape_idx: i64,
    pub img_x: f64,
    pub img_y: f64,
    pub angle: f64,
    pub color: Rgba,
    pub font_size: i64,
    pub center: bool,
    /// The line edit's text.
    pub text: String,
    /// Geometry from `_position_text_edit` (canvas px): x, y, w, h, font px.
    pub geom: (i64, i64, i64, i64, i64),
}

/// Inspector property edits (`_set_shape_prop`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prop {
    Color(Rgba),
    Width(i64),
    Dashed(bool),
    Strength(i64),
    Opacity(f64),
}

/// Keys `_handle_key` looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Question,
    Space,
    Delete,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    BracketLeft,
    BracketRight,
    Digit(u8),
    Letter(char),
}

/// What a key press asks the dialog to do besides editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct KeyOutcome {
    pub handled: bool,
    pub close_dialog: bool,
    pub close_shortcuts: bool,
    pub toggle_shortcuts: bool,
}

/// What the floating inspector showed at its last `_update_inspector`
/// (Python refreshes it only at certain call sites, so it can lag).
#[derive(Clone, Debug)]
pub struct InspSnap {
    pub shape: Shape,
    pub recent: Vec<String>,
}

/// Result of a press the UI must act on itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// nothing for the UI to do
    Done,
    /// Space is held: the UI pans its scroll area
    Pan,
}

pub struct Editor {
    pub img: Arc<Image>,
    pub shapes: Vec<Shape>,
    pub drawing: Option<Shape>,
    pub drag_idx: i64,
    pub drag_prev: (f64, f64),
    pub drag_mode: DragMode,
    pub drag_handle: Option<Handle>,
    pub drag_anchor: Option<(f64, f64)>,
    pub gesture_dirty: bool,
    pub selected: i64,
    pub hover_idx: i64,
    pub hover_handle: Option<Handle>,
    pub tool: Tool,
    pub color: Rgba,
    pub line_width: i64,
    pub font_size: i64,
    pub dashed: bool,
    pub recent_colors: Vec<String>,
    pub crop: Option<Crop>,
    pub exporting: bool,
    pub space_down: bool,
    pub eyedrop: Option<Eyedrop>,
    pub text_edit: Option<TextEdit>,
    pub cursor: Cursor,
    history: Vec<Snap>,
    hist_idx: i64,
    /// `_nudge_timer`: due time (ms, on the `now` clock) while active.
    timer_due: Option<f64>,
    /// The UI's clock in ms (for the history timer).
    pub now: f64,
    pub fit_scale: f64,
    pub zoom: f64,
    pub scale: f64,
    pub disp_w: i64,
    pub disp_h: i64,
    /// Set whenever the canvas needs a repaint (`self._canvas.update()`).
    pub dirty: bool,
    /// The inspector as last laid out (`None`: hidden).
    pub insp: Option<InspSnap>,
    /// Bumped on every `_update_inspector` / hide.
    pub insp_seq: u64,
    /// Undo / redo button states (`_refresh_undo_redo`).
    pub undo_enabled: bool,
    pub redo_enabled: bool,
}

impl Editor {
    /// `SnapshotEditorDialog.__init__` (model part). `avail` is the screen's
    /// available size (logical px), as `_widget_available_geometry` gives it.
    pub fn new(img: Arc<Image>, avail: (f64, f64)) -> Editor {
        let (iw, ih) = (img.w as f64, img.h as f64);
        let max_w = avail.0 - 120.0;
        let max_h = avail.1 - 220.0;
        let fit = 1.0f64.min(max_w / iw.max(1.0)).min(max_h / ih.max(1.0)).max(0.02);
        let mut ed = Editor {
            img,
            shapes: Vec::new(),
            drawing: None,
            drag_idx: -1,
            drag_prev: (0.0, 0.0),
            drag_mode: DragMode::None,
            drag_handle: None,
            drag_anchor: None,
            gesture_dirty: false,
            selected: -1,
            hover_idx: -1,
            hover_handle: None,
            tool: Tool::Select,
            color: [0xff, 0x44, 0x44, 255],
            line_width: 3,
            font_size: 20,
            dashed: false,
            recent_colors: Vec::new(),
            crop: None,
            exporting: false,
            space_down: false,
            eyedrop: None,
            text_edit: None,
            cursor: Cursor::Arrow,
            history: Vec::new(),
            hist_idx: -1,
            timer_due: None,
            now: 0.0,
            fit_scale: fit,
            zoom: 1.0,
            scale: fit,
            disp_w: 1,
            disp_h: 1,
            dirty: true,
            insp: None,
            insp_seq: 0,
            undo_enabled: false,
            redo_enabled: false,
        };
        ed.disp_w = 1.max(trunc(iw * ed.scale));
        ed.disp_h = 1.max(trunc(ih * ed.scale));
        ed.push_history();
        ed.apply_zoom();
        ed
    }

    pub fn img_size(&self) -> (f64, f64) {
        (self.img.w as f64, self.img.h as f64)
    }

    fn update(&mut self) {
        self.dirty = true;
    }

    // ============================================================ helpers

    /// `_to_img`
    pub fn to_img(&self, cx: f64, cy: f64) -> (f64, f64) {
        (cx / self.scale, cy / self.scale)
    }

    pub fn sel_shape(&self) -> Option<&Shape> {
        if self.selected >= 0 {
            self.shapes.get(self.selected as usize)
        } else {
            None
        }
    }

    fn sel_shape_mut(&mut self) -> Option<&mut Shape> {
        if self.selected >= 0 {
            self.shapes.get_mut(self.selected as usize)
        } else {
            None
        }
    }

    /// `_select`
    pub fn select(&mut self, idx: i64) {
        self.selected = idx;
        self.update();
        self.update_inspector();
    }

    /// `_update_inspector`
    pub fn update_inspector(&mut self) {
        let show = self.drawing.is_none() && !self.exporting && !self.text_edit_active();
        self.insp = match (show, self.sel_shape()) {
            (true, Some(s)) => Some(InspSnap { shape: s.clone(), recent: self.recent_colors.clone() }),
            _ => None,
        };
        self.insp_seq += 1;
    }

    fn hide_inspector(&mut self) {
        self.insp = None;
        self.insp_seq += 1;
    }

    /// `_refresh_undo_redo`
    fn refresh_undo_redo(&mut self) {
        self.undo_enabled = self.hist_idx > 0 || self.text_edit_active();
        self.redo_enabled = self.hist_idx < self.history.len() as i64 - 1;
    }

    /// `_select_tool`
    pub fn select_tool(&mut self, tool: Tool) {
        if self.text_edit_active() {
            self.commit_text_edit();
        }
        self.tool = tool;
        self.hover_handle = None;
        self.cursor = match tool {
            Tool::Select => Cursor::Arrow,
            Tool::Text => Cursor::IBeam,
            _ => Cursor::Cross,
        };
    }

    /// `_set_default_width`
    pub fn set_default_width(&mut self, val: i64) {
        self.line_width = val.clamp(1, 20);
        if let Some(s) = self.sel_shape() {
            if s.kind.is_stroke() {
                let w = self.line_width;
                self.set_shape_prop(Prop::Width(w));
            }
        }
    }

    /// `_on_dash_toggled`
    pub fn set_dashed(&mut self, on: bool) {
        self.dashed = on;
    }

    /// `_pick_preset_color`
    pub fn pick_preset_color(&mut self, hex: &str) {
        if let Some(c) = parse_color(hex) {
            self.color = c;
        }
        self.push_recent_color(hex);
    }

    /// `_apply_default_color` (also `_pick_color` after the colour dialog).
    pub fn apply_default_color(&mut self, c: Rgba) {
        self.color = c;
        self.push_recent_color(&color_name(c));
    }

    /// `_push_recent_color`
    pub fn push_recent_color(&mut self, hex: &str) {
        let h = parse_color(hex).map(color_name).unwrap_or_else(|| "#000000".into());
        let mut out = vec![h.clone()];
        out.extend(self.recent_colors.iter().filter(|c| **c != h).cloned());
        out.truncate(6);
        self.recent_colors = out;
    }

    /// `_sample_image_color`
    pub fn sample_image_color(&self, x: f64, y: f64) -> Option<Rgba> {
        let (ix, iy) = (trunc(x), trunc(y));
        if ix >= 0 && iy >= 0 && (ix as u32) < self.img.w && (iy as u32) < self.img.h {
            Some(self.img.pixel(ix as u32, iy as u32))
        } else {
            None
        }
    }

    /// `_toolbar_eyedrop` / `_inspector_eyedrop`
    pub fn arm_eyedrop(&mut self, target: Eyedrop) {
        if target == Eyedrop::Shape && self.sel_shape().is_none() {
            // the lambda would no-op on apply; arming is still harmless
        }
        self.eyedrop = Some(target);
        self.cursor = Cursor::Cross;
    }

    // ============================================================ inspector

    /// `_set_shape_prop`
    pub fn set_shape_prop(&mut self, p: Prop) {
        let Some(s) = self.sel_shape_mut() else {
            return;
        };
        match p {
            Prop::Color(c) => s.color = Some(c),
            Prop::Width(w) => s.width = Some(w),
            Prop::Dashed(d) => s.dashed = Some(d),
            Prop::Strength(v) => s.strength = Some(v),
            Prop::Opacity(o) => s.opacity = Some(o),
        }
        if let Prop::Color(c) = p {
            self.push_recent_color(&color_name(c));
        }
        self.update();
        self.schedule_history();
        self.update_inspector();
    }

    /// `_on_inspector_text` (the inspector's Text / Label field, per keystroke).
    pub fn inspector_text(&mut self, txt: &str) {
        let fs = self.font_size;
        let Some(s) = self.sel_shape_mut() else {
            return;
        };
        if s.kind == Kind::Text {
            s.text = Some(txt.to_string());
        } else if !txt.is_empty() {
            s.label = Some(txt.to_string());
            if s.label_font_size.is_none() {
                s.label_font_size = Some(fs);
            }
        } else {
            s.label = None;
            s.label_font_size = None;
        }
        self.update();
        self.schedule_history();
    }

    /// `_on_inspector_font`
    pub fn inspector_font(&mut self, val: i64) {
        let Some(s) = self.sel_shape_mut() else {
            return;
        };
        if s.kind == Kind::Text {
            s.font_size = Some(val);
        } else {
            s.label_font_size = Some(val);
        }
        self.update();
        self.schedule_history();
    }

    /// `_z_selected`: 'back' | 'backward' | 'forward' | 'front'
    pub fn z_selected(&mut self, direction: &str) {
        let i = self.selected;
        let n = self.shapes.len() as i64;
        if i < 0 || n < 2 {
            return;
        }
        let sh = self.shapes.remove(i as usize);
        let ni = match direction {
            "back" => 0,
            "front" => n - 1,
            "backward" => (i - 1).max(0),
            _ => (i + 1).min(n - 1),
        };
        self.shapes.insert(ni as usize, sh);
        self.selected = ni;
        self.push_history();
        self.update();
        self.update_inspector();
    }

    /// `_duplicate_selected`
    pub fn duplicate_selected(&mut self) {
        if self.selected < 0 {
            return;
        }
        let ni = self.duplicate_shape(self.selected as usize);
        self.move_shape(ni, 12.0, 12.0);
        self.select(ni as i64);
        self.push_history();
        self.update();
    }

    /// `_delete_selected`
    pub fn delete_selected(&mut self) {
        let i = self.selected;
        if !(0 <= i && (i as usize) < self.shapes.len()) {
            return;
        }
        self.shapes.remove(i as usize);
        self.selected = -1;
        self.end_drag();
        match self.text_edit.as_mut() {
            Some(te) if te.shape_idx == i => self.hide_text_edit(),
            Some(te) if te.shape_idx > i => te.shape_idx -= 1,
            _ => {}
        }
        self.push_history();
        self.update();
        self.update_inspector();
    }

    /// `_position_inspector` for an inspector of size `iw` × `ih`.
    pub fn position_inspector(&self, s: &Shape, iw: i64, ih: i64) -> (i64, i64) {
        let (x, y, w, h) = shape_bounds(s);
        let k = self.scale;
        let (left, top) = (trunc(x * k), trunc(y * k));
        let (bw, bh) = (trunc(w * k), trunc(h * k));
        let (dw, dh) = (self.disp_w, self.disp_h);
        let mut px = 4.max((left + bw.div_euclid(2) - iw.div_euclid(2)).min(4.max(dw - iw - 4)));
        let gap = 12;
        let above = top - ih - gap;
        let below = top + bh + gap;
        let py;
        if above >= 4 {
            py = above;
        } else if below + ih <= dh - 4 {
            py = below;
        } else {
            py = 4.max((dh - ih - 4).min(top));
            if left + bw + gap + iw <= dw - 4 {
                px = left + bw + gap;
            } else if left - gap - iw >= 4 {
                px = left - gap - iw;
            }
        }
        (px, 4.max(py))
    }

    // ============================================================ zoom

    /// `_apply_zoom`
    pub fn apply_zoom(&mut self) {
        let (iw, ih) = self.img_size();
        self.scale = (self.fit_scale * self.zoom).min(8.0).max(0.02);
        self.disp_w = 1.max(trunc(iw * self.scale));
        self.disp_h = 1.max(trunc(ih * self.scale));
        self.update();
        self.update_inspector();
    }

    /// `_max_zoom`
    pub fn max_zoom(&self) -> f64 {
        1.0f64.max(8.0 / self.fit_scale.max(1e-6))
    }

    /// `_set_zoom`
    pub fn set_zoom(&mut self, z: f64) {
        self.zoom = 1.0f64.max(self.max_zoom().min(z));
        self.apply_zoom();
    }

    /// `_zoom_by`
    pub fn zoom_by(&mut self, factor: f64) {
        self.set_zoom(self.zoom * factor);
    }

    /// `_zoom_actual` (the "N%" button: 1:1 image pixels)
    pub fn zoom_actual(&mut self) {
        self.set_zoom(1.0 / self.fit_scale);
    }

    /// The fit state the zoom buttons follow: (fit, zoom-in enabled).
    pub fn zoom_states(&self) -> (bool, bool) {
        ((self.zoom - 1.0).abs() < 1e-4, self.zoom < self.max_zoom() - 1e-4)
    }

    /// Test hook: force the fit scale (the Python harness does the same).
    pub fn set_fit_scale(&mut self, fit: f64) {
        self.fit_scale = fit;
        self.zoom = 1.0;
        self.apply_zoom();
    }

    // ============================================================ history

    fn snapshot_state(&self) -> Snap {
        Snap { shapes: self.shapes.clone(), crop: self.crop.clone() }
    }

    /// `_push_history`
    pub fn push_history(&mut self) {
        self.timer_due = None;
        if self.hist_idx < self.history.len() as i64 - 1 {
            self.history.truncate((self.hist_idx + 1) as usize);
        }
        self.history.push(self.snapshot_state());
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.hist_idx = self.history.len() as i64 - 1;
        self.refresh_undo_redo();
    }

    /// `_schedule_history` (restarts the single-shot timer).
    pub fn schedule_history(&mut self) {
        self.timer_due = Some(self.now + HISTORY_DELAY_MS);
    }

    pub fn timer_active(&self) -> bool {
        self.timer_due.is_some()
    }

    /// Fire the coalescing timer when it is due (call every frame).
    pub fn tick(&mut self, now: f64) {
        self.now = now;
        if matches!(self.timer_due, Some(t) if t <= now) {
            self.push_history();
        }
    }

    /// Fire the timer now (test hook: time passed).
    pub fn fire_timer(&mut self) {
        if self.timer_due.is_some() {
            self.push_history();
        }
    }

    /// `_flush_history`
    pub fn flush_history(&mut self) {
        if self.timer_due.is_some() {
            self.push_history();
        }
    }

    fn restore_history(&mut self, idx: i64) {
        if !(0 <= idx && (idx as usize) < self.history.len()) {
            return;
        }
        self.hist_idx = idx;
        let snap = self.history[idx as usize].clone();
        self.shapes = snap.shapes;
        self.crop = snap.crop;
        self.end_drag();
        if self.selected >= self.shapes.len() as i64 {
            self.selected = -1;
        }
        self.refresh_undo_redo();
        self.update();
        self.update_inspector();
    }

    pub fn can_undo(&self) -> bool {
        self.hist_idx > 0 || self.text_edit_active()
    }

    pub fn can_redo(&self) -> bool {
        self.hist_idx < self.history.len() as i64 - 1
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn hist_idx(&self) -> i64 {
        self.hist_idx
    }

    /// `_undo`
    pub fn undo(&mut self) {
        if self.text_edit_active() {
            self.cancel_text_edit();
            return;
        }
        self.flush_history();
        if self.hist_idx > 0 {
            self.restore_history(self.hist_idx - 1);
        }
    }

    /// `_redo`
    pub fn redo(&mut self) {
        if self.text_edit_active() {
            return;
        }
        self.flush_history();
        if self.hist_idx < self.history.len() as i64 - 1 {
            self.restore_history(self.hist_idx + 1);
        }
    }

    /// `_clear_all`
    pub fn clear_all(&mut self) {
        if self.text_edit_active() {
            self.cancel_text_edit();
        }
        if self.shapes.is_empty() && self.crop.is_none() {
            return;
        }
        self.shapes.clear();
        self.crop = None;
        self.selected = -1;
        self.end_drag();
        self.push_history();
        self.update();
        self.update_inspector();
    }

    // ============================================================ crop

    /// `_set_crop`
    pub fn set_crop(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let (iw, ih) = self.img_size();
        let x = 0.0f64.max(x.min(iw));
        let y = 0.0f64.max(y.min(ih));
        self.crop = Some(Crop { x, y, w: (iw - x).min(w), h: (ih - y).min(h) });
        self.push_history();
        self.update();
    }

    /// `_clear_crop`
    pub fn clear_crop(&mut self) {
        if self.crop.is_none() {
            return;
        }
        self.crop = None;
        self.push_history();
        self.update();
    }

    /// The crop chip text (`_update_crop_chip`).
    pub fn crop_chip_text(&self) -> Option<String> {
        let c = self.crop.as_ref()?;
        Some(format!("Cropped {} x {}", super::pymath::round_int(c.w), super::pymath::round_int(c.h)))
    }

    // ============================================================ text edit

    pub fn text_edit_active(&self) -> bool {
        self.text_edit.is_some()
    }

    /// `_should_skip_text_shape_paint`
    pub fn should_skip_text_shape_paint(&self, idx: usize, s: &Shape) -> bool {
        matches!(&self.text_edit, Some(te) if te.shape_idx == idx as i64) && s.kind == Kind::Text
    }

    /// `_is_editing_shape_label` (by index: the Python check is identity).
    pub fn is_editing_shape_label(&self, idx: Option<usize>) -> bool {
        let Some(te) = &self.text_edit else {
            return false;
        };
        let (Some(i), true) = (idx, te.shape_idx >= 0) else {
            return false;
        };
        te.shape_idx as usize == i && self.shapes.get(i).is_some_and(|s| s.kind != Kind::Text)
    }

    /// `_position_text_edit` geometry: (x, y, w, h, font px).
    fn text_edit_geom(&self, img_x: f64, img_y: f64, font_size: i64, initial: &str, center: bool) -> (i64, i64, i64, i64, i64) {
        let fs = font_size as f64;
        let px = 10.max(trunc(fs * self.scale));
        let n = py_len(if initial.is_empty() { "M" } else { initial }).max(4) as f64;
        let est_w = 80.max(trunc(n * fs * 0.65 * self.scale) + 16);
        let est_h = px + 10;
        let dx = trunc(img_x * self.scale);
        let dy = trunc(img_y * self.scale);
        let x = if center { dx - est_w.div_euclid(2) } else { dx };
        let y = if center { dy - est_h.div_euclid(2) } else { dy };
        let x = 0.max(x.min(self.disp_w - est_w));
        let y = 0.max(y.min(self.disp_h - est_h));
        (x, y, est_w, est_h, px)
    }

    /// `_begin_text_edit`
    #[allow(clippy::too_many_arguments)]
    pub fn begin_text_edit(&mut self, shape_idx: i64, img_x: f64, img_y: f64, angle: f64, initial: &str, color: Option<Rgba>, font_size: Option<i64>, center: bool) {
        self.commit_text_edit();
        let col = color.unwrap_or(self.color);
        let fs = font_size.unwrap_or(self.font_size);
        let geom = self.text_edit_geom(img_x, img_y, fs, initial, center);
        self.text_edit = Some(TextEdit {
            shape_idx,
            img_x,
            img_y,
            angle,
            color: col,
            font_size: fs,
            center,
            text: initial.to_string(),
            geom,
        });
        self.hide_inspector();
        self.update();
    }

    /// `_begin_edit_shape_text`
    pub fn begin_edit_shape_text(&mut self, idx: usize) {
        if idx >= self.shapes.len() {
            return;
        }
        self.selected = idx as i64;
        let s = self.shapes[idx].clone();
        if s.kind == Kind::Text {
            self.begin_text_edit(
                idx as i64,
                s.x,
                s.y,
                0.0,
                s.text.as_deref().unwrap_or(""),
                s.color,
                Some(s.font_size.unwrap_or(self.font_size)),
                false,
            );
        } else {
            let (ax, ay, angle, fs, col) = shape_label_anchor(&s, self.font_size);
            self.begin_text_edit(idx as i64, ax, ay, angle, s.label.as_deref().unwrap_or(""), Some(col), Some(fs), true);
        }
    }

    fn hide_text_edit(&mut self) {
        self.text_edit = None;
        self.update();
        self.update_inspector();
    }

    /// `_cancel_text_edit`
    pub fn cancel_text_edit(&mut self) {
        if !self.text_edit_active() {
            return;
        }
        self.hide_text_edit();
    }

    /// `_commit_text_edit`
    pub fn commit_text_edit(&mut self) {
        let Some(te) = self.text_edit.clone() else {
            return;
        };
        let mut mutated = false;
        let text = te.text.trim().to_string();
        let idx = te.shape_idx;
        if idx >= 0 {
            let iu = idx as usize;
            if self.shapes[iu].kind == Kind::Text {
                if !text.is_empty() {
                    if self.shapes[iu].text.as_deref() != Some(text.as_str()) {
                        self.shapes[iu].text = Some(text);
                        mutated = true;
                    }
                } else {
                    self.shapes.remove(iu);
                    mutated = true;
                    if self.selected == idx {
                        self.selected = -1;
                    } else if self.selected > idx {
                        self.selected -= 1;
                    }
                }
            } else if !text.is_empty() {
                let fs = self.font_size;
                let s = &mut self.shapes[iu];
                if s.label.as_deref() != Some(text.as_str()) {
                    s.label = Some(text);
                    mutated = true;
                }
                if s.label_font_size.is_none() {
                    s.label_font_size = Some(fs);
                }
            } else if self.shapes[iu].label.is_some() {
                self.shapes[iu].label = None;
                self.shapes[iu].label_font_size = None;
                mutated = true;
            }
        } else if !text.is_empty() {
            self.shapes.push(Shape::text_shape(self.color, self.font_size, te.img_x, te.img_y, text));
            self.selected = self.shapes.len() as i64 - 1;
            mutated = true;
        }
        self.hide_text_edit();
        if mutated {
            self.push_history();
        }
    }

    // ============================================================ hit testing

    /// `_next_badge_number`
    pub fn next_badge_number(&self) -> i64 {
        1 + self.shapes.iter().filter(|s| s.kind == Kind::Badge).map(|s| s.n.unwrap_or(0)).max().unwrap_or(0)
    }

    /// `_hit_test`
    pub fn hit_test(&self, x: f64, y: f64) -> i64 {
        let thr = 10.0 / self.scale.max(0.01);
        for i in (0..self.shapes.len()).rev() {
            let s = &self.shapes[i];
            let t = s.kind;
            if t == Kind::Badge {
                if hypot(x - s.x, y - s.y) <= s.r_or_15() + thr {
                    return i as i64;
                }
            } else if t.is_line() {
                let d = point_to_seg_dist(x, y, s.x1, s.y1, s.x2, s.y2);
                let w = match s.width.unwrap_or(2) {
                    0 => 2.0,
                    v => v as f64,
                };
                let half = if t == Kind::Highlight { (w * 3.0).max(10.0) / 2.0 } else { w };
                if d < thr + half {
                    return i as i64;
                }
            } else if t.is_box() {
                let (mut rx, mut ry, mut rw, mut rh) = (s.x, s.y, s.w, s.h);
                if rw < 0.0 {
                    rx += rw;
                    rw = -rw;
                }
                if rh < 0.0 {
                    ry += rh;
                    rh = -rh;
                }
                if rx - thr <= x && x <= rx + rw + thr && ry - thr <= y && y <= ry + rh + thr {
                    return i as i64;
                }
            } else if t == Kind::Text {
                let fs = s.font_size.unwrap_or(20) as f64;
                let approx_w = py_len(s.text.as_deref().unwrap_or("")) as f64 * fs * 0.65;
                if s.x - thr <= x && x <= s.x + approx_w + thr && s.y - thr <= y && y <= s.y + fs + thr {
                    return i as i64;
                }
            }
        }
        -1
    }

    /// `_move_shape`
    pub fn move_shape(&mut self, idx: usize, dx: f64, dy: f64) {
        let s = &mut self.shapes[idx];
        if s.kind.is_line() {
            s.x1 += dx;
            s.y1 += dy;
            s.x2 += dx;
            s.y2 += dy;
        } else {
            s.x += dx;
            s.y += dy;
        }
    }

    /// `_duplicate_shape`
    pub fn duplicate_shape(&mut self, idx: usize) -> usize {
        self.shapes.push(self.shapes[idx].clone());
        self.shapes.len() - 1
    }

    /// `_hit_control_point`
    pub fn hit_control_point(&self, x: f64, y: f64) -> Option<Handle> {
        let s = self.sel_shape()?;
        let pts = control_points(s);
        if pts.is_empty() {
            return None;
        }
        let thr = 8.0f64.max(10.0 / self.scale.max(0.01));
        pts.into_iter().find(|&(_, hx, hy)| hypot(x - hx, y - hy) <= thr).map(|(h, _, _)| h)
    }

    /// `_cursor_for_handle`
    pub fn cursor_for_handle(h: Handle) -> Cursor {
        match h {
            Handle::NW | Handle::SE => Cursor::SizeFDiag,
            Handle::NE | Handle::SW => Cursor::SizeBDiag,
            Handle::N | Handle::S => Cursor::SizeVer,
            Handle::E | Handle::W => Cursor::SizeHor,
            _ => Cursor::Cross,
        }
    }

    /// `_resize_shape_by_handle`
    pub fn resize_shape_by_handle(&mut self, idx: usize, handle: Handle, x: f64, y: f64, force_snap: bool) {
        let anchor = self.drag_anchor;
        let s = &mut self.shapes[idx];
        let t = s.kind;
        if t.is_line() {
            match handle {
                Handle::Start => {
                    let (a, b) = snap_line_end(s.x2, s.y2, x, y, force_snap);
                    s.x1 = a;
                    s.y1 = b;
                }
                Handle::End => {
                    let (a, b) = snap_line_end(s.x1, s.y1, x, y, force_snap);
                    s.x2 = a;
                    s.y2 = b;
                }
                _ => {}
            }
            return;
        }
        if !t.is_box() {
            return;
        }
        match handle {
            Handle::N => {
                let bottom = s.y + s.h;
                s.y = y.min(bottom);
                s.h = (bottom - y).abs();
            }
            Handle::S => {
                let top = s.y;
                s.y = top.min(y);
                s.h = (y - top).abs();
            }
            Handle::W => {
                let right = s.x + s.w;
                s.x = x.min(right);
                s.w = (right - x).abs();
            }
            Handle::E => {
                let left = s.x;
                s.x = left.min(x);
                s.w = (x - left).abs();
            }
            Handle::NW | Handle::NE | Handle::SE | Handle::SW => {
                let Some((ax, ay)) = anchor else {
                    return;
                };
                let (mut x1, mut y1) = (x, y);
                if force_snap {
                    let (dx, dy) = (x1 - ax, y1 - ay);
                    let size = dx.abs().min(dy.abs());
                    x1 = ax + if dx < 0.0 { -size } else { size };
                    y1 = ay + if dy < 0.0 { -size } else { size };
                }
                s.x = x1.min(ax);
                s.y = y1.min(ay);
                s.w = (x1 - ax).abs();
                s.h = (y1 - ay).abs();
            }
            _ => {}
        }
    }

    // ============================================================ mouse

    /// `_AnnotationCanvas.mousePressEvent` (left button) at canvas (cx, cy).
    pub fn mouse_press(&mut self, cx: f64, cy: f64, ctrl: bool) -> Press {
        if self.space_down {
            self.cursor = Cursor::ClosedHand;
            return Press::Pan;
        }
        if self.text_edit_active() && self.tool != Tool::Text {
            self.commit_text_edit();
        }
        let (x, y) = self.to_img(cx, cy);

        if let Some(target) = self.eyedrop.take() {
            let col = self.sample_image_color(x, y);
            self.cursor = Cursor::Arrow;
            if let Some(c) = col {
                match target {
                    Eyedrop::Default => self.apply_default_color(c),
                    Eyedrop::Shape => self.set_shape_prop(Prop::Color(c)),
                }
            }
            return Press::Done;
        }

        if self.tool == Tool::Text {
            let hit = self.hit_test(x, y);
            if hit >= 0 && self.shapes[hit as usize].kind == Kind::Text {
                self.select(hit);
                return Press::Done;
            }
            let (col, fs) = (self.color, self.font_size);
            self.begin_text_edit(-1, x, y, 0.0, "", Some(col), Some(fs), false);
            return Press::Done;
        }

        if self.tool == Tool::Badge {
            let n = self.next_badge_number();
            self.shapes.push(Shape::badge(self.color, x, y, n));
            self.select(self.shapes.len() as i64 - 1);
            self.push_history();
            return Press::Done;
        }

        if self.tool == Tool::Crop {
            self.selected = -1;
            self.drawing = Some(Shape::crop_drawing(x, y));
            self.update();
            return Press::Done;
        }

        let handle = self.hit_control_point(x, y);
        if let (Some(h), true) = (handle, self.selected >= 0) {
            self.drag_idx = self.selected;
            self.drag_mode = DragMode::Handle;
            self.drag_handle = Some(h);
            self.drag_anchor = handle_anchor(&self.shapes[self.drag_idx as usize], h);
            self.gesture_dirty = false;
            self.cursor = Self::cursor_for_handle(h);
            return Press::Done;
        }

        let hit = self.hit_test(x, y);
        if hit >= 0 {
            if ctrl {
                let ni = self.duplicate_shape(hit as usize) as i64;
                self.select(ni);
                self.drag_idx = ni;
                self.drag_prev = (x, y);
                self.drag_mode = DragMode::Move;
                self.drag_handle = None;
                self.drag_anchor = None;
                self.gesture_dirty = true;
                self.cursor = Cursor::SizeAll;
                return Press::Done;
            }
            self.select(hit);
            self.drag_idx = hit;
            self.drag_prev = (x, y);
            self.drag_mode = DragMode::Move;
            self.drag_handle = None;
            self.drag_anchor = None;
            self.gesture_dirty = false;
            self.cursor = Cursor::SizeAll;
            return Press::Done;
        }

        // Empty space.
        self.select(-1);
        if self.tool == Tool::Select {
            self.update();
            return Press::Done;
        }
        let kind = self.tool.kind().unwrap_or(Kind::Line);
        let mut d = Shape::drawing(kind, self.color, self.line_width, self.dashed, x, y);
        if self.tool == Tool::Blur {
            d.strength = Some(4);
        }
        self.drawing = Some(d);
        Press::Done
    }

    /// `_finish_box_drag`
    fn finish_box_drag(d: &mut Shape, x: f64, y: f64, shift: bool) {
        if d.kind.is_line() {
            let (a, b) = snap_line_end(d.x1, d.y1, x, y, shift);
            d.x2 = a;
            d.y2 = b;
        } else {
            d.x2 = x;
            d.y2 = y;
            let (x1, y1) = (d.x1, d.y1);
            if shift {
                let (bx, by, bw, bh) = constrain_box(x1, y1, x, y);
                d.x = bx;
                d.y = by;
                d.w = bw;
                d.h = bh;
            } else {
                d.x = x1.min(x);
                d.y = y1.min(y);
                d.w = (x - x1).abs();
                d.h = (y - y1).abs();
            }
        }
    }

    /// `mouseMoveEvent` (no pan in progress — the UI pans itself).
    pub fn mouse_move(&mut self, cx: f64, cy: f64, shift: bool) {
        let (x, y) = self.to_img(cx, cy);
        if self.drag_mode == DragMode::Handle && self.drag_idx >= 0 && self.drag_handle.is_some() {
            let h = self.drag_handle.unwrap();
            self.resize_shape_by_handle(self.drag_idx as usize, h, x, y, shift);
            self.gesture_dirty = true;
            self.update();
        } else if self.drag_mode == DragMode::Move && self.drag_idx >= 0 {
            let (px, py) = self.drag_prev;
            self.move_shape(self.drag_idx as usize, x - px, y - py);
            self.drag_prev = (x, y);
            self.gesture_dirty = true;
            self.update();
            self.update_inspector();
        } else if let Some(d) = self.drawing.as_mut() {
            Self::finish_box_drag(d, x, y, shift);
            self.update();
        } else {
            if self.space_down {
                self.cursor = Cursor::OpenHand;
                return;
            }
            let handle = self.hit_control_point(x, y);
            self.hover_handle = handle;
            if let Some(h) = handle {
                self.cursor = Self::cursor_for_handle(h);
                return;
            }
            let hit = self.hit_test(x, y);
            self.hover_idx = hit;
            self.cursor = if self.tool == Tool::Text {
                Cursor::IBeam
            } else if hit >= 0 {
                Cursor::SizeAll
            } else if self.tool == Tool::Select {
                Cursor::Arrow
            } else {
                Cursor::Cross
            };
        }
    }

    /// The shape being dragged is gone, or another one has its number: the
    /// button is still down, but nothing follows the pointer any more.
    fn end_drag(&mut self) {
        self.drag_idx = -1;
        self.drag_mode = DragMode::None;
        self.drag_handle = None;
        self.drag_anchor = None;
        self.gesture_dirty = false;
    }

    /// End of a Space-drag pan (`mouseReleaseEvent` with `_pan_origin`).
    pub fn end_pan(&mut self) {
        self.cursor = if self.space_down { Cursor::OpenHand } else { Cursor::Arrow };
    }

    /// `mouseReleaseEvent` (left button, no pan in progress).
    pub fn mouse_release(&mut self, cx: f64, cy: f64, shift: bool) {
        if matches!(self.drag_mode, DragMode::Move | DragMode::Handle) && self.drag_idx >= 0 {
            let changed = self.gesture_dirty;
            self.end_drag();
            if changed {
                self.push_history();
            }
            self.cursor = if self.selected >= 0 { Cursor::SizeAll } else { Cursor::Arrow };
            self.update();
            self.update_inspector();
        } else if self.drawing.is_some() {
            let (x, y) = self.to_img(cx, cy);
            // The preview stays set while the new shape is selected, so the
            // inspector stays hidden (as in Python).
            Self::finish_box_drag(self.drawing.as_mut().unwrap(), x, y, shift);
            let d = self.drawing.clone().unwrap();
            let span = (d.x2 - d.x1).abs().max((d.y2 - d.y1).abs()).max(d.w.abs()).max(d.h.abs());
            if d.kind == Kind::Crop {
                if span > 2.0 {
                    self.set_crop(d.x, d.y, d.w, d.h);
                }
            } else if span > 2.0 {
                self.shapes.push(d);
                self.select(self.shapes.len() as i64 - 1);
                self.push_history();
            }
            self.drawing = None;
            self.update();
        }
    }

    /// `contextMenuEvent`: right click only selects.
    pub fn context_click(&mut self, cx: f64, cy: f64) {
        let (x, y) = self.to_img(cx, cy);
        let idx = self.hit_test(x, y);
        if idx >= 0 {
            self.select(idx);
            self.update();
        }
    }

    /// `mouseDoubleClickEvent` (left button).
    pub fn double_click(&mut self, cx: f64, cy: f64) {
        let (x, y) = self.to_img(cx, cy);
        let mut idx = self.hit_test(x, y);
        if idx >= 0 && self.text_edit_active() {
            // This may remove a text, which gives the others new numbers.
            self.commit_text_edit();
            idx = self.hit_test(x, y);
        }
        if idx < 0 {
            return;
        }
        if matches!(self.shapes[idx as usize].kind, Kind::Badge | Kind::Blur | Kind::Highlight) {
            self.select(idx);
            self.update();
            return;
        }
        self.selected = idx;
        self.drag_idx = -1;
        self.drag_mode = DragMode::None;
        self.drag_handle = None;
        self.drag_anchor = None;
        self.begin_edit_shape_text(idx as usize);
        self.update();
    }

    // ============================================================ keyboard

    /// `_handle_key`. `typing`: a line edit (the inspector field) has focus;
    /// `ctrl` / `alt`: Command / Option on macOS, like Qt's modifiers.
    pub fn handle_key(&mut self, key: Key, shift: bool, ctrl: bool, alt: bool, autorepeat: bool, typing: bool, shortcuts_open: bool) -> KeyOutcome {
        let done = KeyOutcome { handled: true, ..Default::default() };
        if key == Key::Escape {
            if shortcuts_open {
                return KeyOutcome { close_shortcuts: true, ..done };
            }
            if self.text_edit_active() {
                self.cancel_text_edit();
                return done;
            }
            if self.selected >= 0 {
                self.select(-1);
                self.update();
                return done;
            }
            if self.crop.is_some() {
                self.clear_crop();
                return done;
            }
            if self.tool != Tool::Select {
                self.select_tool(Tool::Select);
                return done;
            }
            return KeyOutcome { close_dialog: true, ..done };
        }
        if typing || self.text_edit_active() {
            return KeyOutcome::default();
        }
        match key {
            Key::Question => KeyOutcome { toggle_shortcuts: true, ..done },
            Key::Space => {
                if autorepeat {
                    return KeyOutcome::default();
                }
                self.space_down = true;
                self.cursor = Cursor::OpenHand;
                done
            }
            Key::Delete | Key::Backspace => {
                if self.selected >= 0 {
                    self.delete_selected();
                } else if self.crop.is_some() {
                    self.clear_crop();
                }
                done
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                if self.selected < 0 {
                    return KeyOutcome::default();
                }
                let step = if shift { 10.0 } else { 1.0 };
                let dx = match key {
                    Key::Left => -step,
                    Key::Right => step,
                    _ => 0.0,
                };
                let dy = match key {
                    Key::Up => -step,
                    Key::Down => step,
                    _ => 0.0,
                };
                self.move_shape(self.selected as usize, dx, dy);
                self.update();
                self.update_inspector();
                self.schedule_history();
                done
            }
            Key::BracketLeft | Key::BracketRight => {
                if self.selected >= 0 {
                    self.z_selected(if key == Key::BracketLeft { "backward" } else { "forward" });
                }
                done
            }
            Key::Digit(d) if !ctrl => {
                self.set_default_width(if d == 0 { 10 } else { d as i64 });
                done
            }
            Key::Letter(c) if !ctrl && !alt => match Tool::for_key(c) {
                Some(t) => {
                    self.select_tool(t);
                    done
                }
                None => KeyOutcome::default(),
            },
            _ => KeyOutcome::default(),
        }
    }

    /// `keyReleaseEvent` for Space.
    pub fn space_released(&mut self) {
        self.space_down = false;
        self.cursor = Cursor::Arrow;
    }
}

#[cfg(test)]
mod tests {
    use super::super::ops::{run_op, Run};
    use super::*;
    use serde_json::{json, Value};

    fn after(ops: Value) -> Editor {
        let mut ed = Editor::new(Arc::new(Image { w: 400, h: 300, px: vec![255; 400 * 300 * 4] }), (4000.0, 4000.0));
        let mut r = Run::default();
        for op in ops.as_array().unwrap() {
            run_op(&mut ed, &mut r, op);
        }
        ed
    }

    /// The button is still down on a shape that is removed.
    #[test]
    fn a_shape_can_go_while_it_is_dragged() {
        for gone in [json!({"op": "delete"}), json!({"op": "undo"}), json!({"op": "clear"})] {
            for at in [(60, 60), (100, 60)] {
                let ed = after(json!([
                    {"op": "tool", "t": "rect"}, {"op": "press", "x": 60, "y": 60}, {"op": "move", "x": 160, "y": 120}, {"op": "release", "x": 160, "y": 120},
                    {"op": "tool", "t": "select"}, {"op": "press", "x": at.0, "y": at.1}, gone,
                    {"op": "move", "x": 200, "y": 200}, {"op": "release", "x": 200, "y": 200},
                ]));
                assert!(ed.shapes.is_empty() && ed.selected == -1, "{gone} at {at:?}");
            }
        }
    }

    /// The text that was emptied goes; the one double-clicked is edited.
    #[test]
    fn from_an_emptied_text_to_another() {
        let text = |x: i32, s: &str| [json!({"op": "press", "x": x, "y": 40}), json!({"op": "release", "x": x, "y": 40}), json!({"op": "text", "s": s}), json!({"op": "commit"})];
        let mut ops = vec![json!({"op": "tool", "t": "text"})];
        ops.extend(text(20, "one"));
        ops.extend(text(200, "two"));
        ops.extend([json!({"op": "dbl", "x": 25, "y": 45}), json!({"op": "text", "s": ""}), json!({"op": "dbl", "x": 205, "y": 45})]);
        let ed = after(Value::Array(ops));
        assert_eq!(ed.shapes.len(), 1);
        assert_eq!(ed.text_edit.map(|t| (t.shape_idx, t.text)), Some((0, "two".to_string())));
    }
}
