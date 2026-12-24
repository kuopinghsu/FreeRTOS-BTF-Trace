#!/usr/bin/env python3
"""Python side of the Snapshot Editor parity check.

Builds scripted and random gesture sequences, replays each one on the real
``SnapshotEditorDialog`` (``builds/btf_viewer.py``) by calling its canvas
event handlers / slots, and records the editor state after every step plus
the final on-screen canvas (``canvas.grab()``) and the exported image
(``_render_final_pixmap``). ``btf-snapshot-dump`` replays the same steps.

    tools/snapshot_dump.py OUT_DIR [--fuzz N] [--dev]

Writes OUT_DIR/py.json, OUT_DIR/img-*.png (inputs) and OUT_DIR/py-<case>-{canvas,export}.png.
"""
import argparse
import importlib.util
import json
import os
import random
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PKG = os.path.join(ROOT, "BTFViewer")

FLOAT_KEYS = {"x", "y", "w", "h", "x1", "y1", "x2", "y2", "r", "opacity"}
INT_KEYS = {"width", "strength", "n", "font_size", "label_font_size"}


def _load_pkg(use_bundle: bool):
    if not use_bundle:
        sys.path.insert(0, PKG)
        from btf_viewer_pkg import stats, cli  # noqa: E402
        return stats, cli
    spec = importlib.util.spec_from_file_location(
        "btf_viewer_bundle", os.path.join(PKG, "builds", "btf_viewer.py"))
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod  # its dataclasses look there
    spec.loader.exec_module(mod)
    return mod, mod


# ------------------------------------------------------------------ inputs

def make_image(path, w, h, seed):
    """A busy, deterministic test image (gradients + per-pixel noise + bars)
    so nearest-neighbour sampling differences are visible."""
    from PIL import Image
    rnd = random.Random(seed)
    im = Image.new("RGB", (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            n = rnd.randrange(48)
            r = (x * 255 // max(1, w - 1) + n) % 256
            g = (y * 255 // max(1, h - 1) + 2 * n) % 256
            b = ((x // 7 + y // 5) * 37 + n) % 256
            if (x // 23) % 5 == 0:
                r, g, b = 240 - n, 240 - n, 235 - n
            px[x, y] = (r, g, b)
    im.save(path)


# ------------------------------------------------------------------ scenarios

def drag(x0, y0, x1, y1, steps=4, shift=False, ctrl=False):
    ops = [{"op": "press", "x": x0, "y": y0, "ctrl": ctrl}]
    for i in range(1, steps + 1):
        t = i / steps
        ops.append({"op": "move", "x": x0 + (x1 - x0) * t, "y": y0 + (y1 - y0) * t, "shift": shift})
    ops.append({"op": "release", "x": x1, "y": y1, "shift": shift})
    return ops


def k(name, **kw):
    d = {"op": "key", "k": name}
    d.update(kw)
    return d


def scenarios():
    S = {}
    S["draw-all"] = (
        [{"op": "tool", "t": "arrow"}] + drag(40, 40, 260, 120)
        + [{"op": "tool", "t": "dblarrow"}] + drag(60, 200, 300, 210)
        + [{"op": "tool", "t": "line"}] + drag(320, 40, 420, 300)
        + [{"op": "tool", "t": "rect"}] + drag(120, 260, 260, 360)
        + [{"op": "tool", "t": "circle"}] + drag(300, 320, 460, 420)
        + [{"op": "tool", "t": "highlight"}] + drag(30, 450, 280, 455)
        + [{"op": "tool", "t": "badge"}, {"op": "press", "x": 500, "y": 60}, {"op": "release", "x": 500, "y": 60},
           {"op": "press", "x": 540, "y": 90}, {"op": "release", "x": 540, "y": 90}]
        + [{"op": "tool", "t": "text"}, {"op": "press", "x": 480, "y": 160}, {"op": "release", "x": 480, "y": 160},
           {"op": "text", "s": "  Hello AV world  "}, {"op": "commit"}]
        + [{"op": "tool", "t": "blur"}] + drag(470, 230, 570, 330)
    )
    S["labels"] = (
        [{"op": "tool", "t": "rect"}] + drag(60, 60, 260, 180)
        + [{"op": "tool", "t": "select"}, {"op": "dbl", "x": 160, "y": 60}, {"op": "text", "s": "Box label"}, {"op": "commit"}]
        + [{"op": "tool", "t": "arrow"}] + drag(300, 300, 80, 380)
        + [{"op": "tool", "t": "select"}, {"op": "dbl", "x": 190, "y": 340}, {"op": "text", "s": "Slanted"}, {"op": "commit"}]
        + [{"op": "tool", "t": "line"}] + drag(320, 60, 520, 60)
        + [{"op": "insp_text", "s": "gap"}, {"op": "font", "v": 28}, {"op": "timer"}]
        + [{"op": "prop", "k": "dashed", "v": True}, {"op": "prop", "k": "width", "v": 7}]
        + [{"op": "tool", "t": "dblarrow"}] + drag(320, 120, 540, 200)
        + [{"op": "insp_text", "s": "two way"}, {"op": "insp_text", "s": ""}, {"op": "insp_text", "s": "back"}]
        + [{"op": "dbl", "x": 160, "y": 60}, {"op": "text", "s": "   "}, {"op": "commit"}]
    )
    S["snap"] = (
        [{"op": "tool", "t": "line"}] + drag(100, 100, 300, 103)
        + drag(100, 150, 300, 260, shift=True)
        + drag(100, 300, 160, 500)
        + [{"op": "tool", "t": "rect"}] + drag(400, 100, 520, 180, shift=True)
        + drag(400, 300, 330, 220, shift=True)
        + [{"op": "tool", "t": "circle"}] + drag(560, 300, 470, 420, shift=True)
        + [{"op": "tool", "t": "arrow"}] + drag(200, 400, 201, 401)
    )
    S["edit"] = (
        [{"op": "tool", "t": "rect"}] + drag(100, 100, 250, 200)
        + [{"op": "tool", "t": "line"}] + drag(300, 100, 450, 250)
        + [{"op": "tool", "t": "select"}]
        + drag(170, 100, 200, 140)
        + drag(400, 280, 410, 300)
        + [{"op": "ctx", "x": 230, "y": 140}]
        + drag(280, 240, 330, 290)
        + drag(130, 140, 90, 90, shift=True)
        + drag(205, 190, 205, 260)
        + drag(280, 190, 300, 190)
        + [{"op": "ctx", "x": 400, "y": 200}]
        + drag(300, 100, 330, 70, shift=True)
        + drag(450, 250, 500, 252)
        + drag(400, 200, 420, 220, ctrl=True)
        + [{"op": "dup"}, {"op": "z", "d": "back"}, {"op": "z", "d": "forward"}, {"op": "z", "d": "front"},
           {"op": "z", "d": "backward"}, {"op": "delete"}, {"op": "undo"}, {"op": "undo"}, {"op": "redo"},
           {"op": "move", "x": 10, "y": 10, "shift": False}, {"op": "move", "x": 175, "y": 110, "shift": False}]
    )
    S["inspector"] = (
        [{"op": "tool", "t": "circle"}] + drag(100, 100, 300, 220)
        + [{"op": "prop", "k": "color", "v": "#44cc44"}, {"op": "prop", "k": "opacity", "v": 0.4},
           {"op": "prop", "k": "width", "v": 12}, {"op": "timer"},
           {"op": "prop", "k": "color", "v": "#0055ff"}, {"op": "prop", "k": "color", "v": "#44cc44"},
           {"op": "undo"}, {"op": "redo"}, {"op": "width", "v": 9}, {"op": "width", "v": 25}, {"op": "dash", "v": True}]
        + [{"op": "tool", "t": "blur"}] + drag(320, 80, 500, 300)
        + [{"op": "prop", "k": "strength", "v": 9}, {"op": "timer"}]
        + [{"op": "tool", "t": "highlight"}] + drag(60, 380, 400, 382)
        + [{"op": "prop", "k": "opacity", "v": 0.7}, {"op": "set_color", "hex": "#ffdd00"},
           {"op": "default_color", "hex": "#123456"}, {"op": "set_color", "hex": "#ff4444"},
           {"op": "tool", "t": "select"}, {"op": "ctx", "x": 200, "y": 381}, {"op": "prop", "k": "color", "v": "#9944ff"}]
        + [{"op": "tool", "t": "badge"}] + [{"op": "press", "x": 450, "y": 400}, {"op": "release", "x": 450, "y": 400}]
        + [{"op": "prop", "k": "opacity", "v": 0.5}, {"op": "clear"}, {"op": "undo"}]
    )
    S["keys"] = (
        [k("R"), {"op": "tool", "t": "rect"}] + drag(100, 100, 200, 180)
        + [k("Left"), k("Left"), k("Down", shift=True), k("Up"), {"op": "timer"}, k("Right")]
        + [k("5"), k("0"), k("3", ctrl=True), k("A")] + drag(300, 100, 400, 140)
        + [k("BracketLeft"), k("BracketRight"), k("BracketLeft"), k("Delete"), k("Backspace"),
           k("Escape"), k("Escape"), k("V"), k("Question"), k("Escape"), k("D", alt=True), k("X"),
           k("Space"), k("Space", repeat=True), {"op": "press", "x": 150, "y": 140}, {"op": "release", "x": 150, "y": 140},
           {"op": "keyup_space"}, {"op": "move", "x": 150, "y": 140, "shift": False}]
        + [k("C")] + drag(50, 50, 400, 300) + [k("Escape"), k("Escape"), k("Escape")]
        + [k("C")] + drag(60, 60, 300, 250) + [k("Delete"), {"op": "undo"}, k("Escape"), k("Escape")]
    )
    S["text"] = (
        [{"op": "tool", "t": "text"}, {"op": "press", "x": 100, "y": 100}, {"op": "release", "x": 100, "y": 100},
         {"op": "text", "s": "First"}, {"op": "press", "x": 100, "y": 300}, {"op": "release", "x": 100, "y": 300},
         {"op": "text", "s": "Second"}, {"op": "undo"}, {"op": "press", "x": 300, "y": 200},
         {"op": "release", "x": 300, "y": 200}, {"op": "text", "s": "Third"}, {"op": "commit"},
         {"op": "press", "x": 110, "y": 105}, {"op": "release", "x": 110, "y": 105},
         {"op": "dbl", "x": 110, "y": 105}, {"op": "text", "s": "First edited"}, {"op": "commit"},
         {"op": "dbl", "x": 305, "y": 205}, {"op": "text", "s": ""}, {"op": "commit"},
         {"op": "font", "v": 36}, {"op": "press", "x": 500, "y": 400}, {"op": "release", "x": 500, "y": 400},
         {"op": "text", "s": "x"}, {"op": "tool", "t": "select"},
         {"op": "dbl", "x": 112, "y": 108}, {"op": "text", "s": "Esc"}, k("Escape"),
         {"op": "tool", "t": "text"}, {"op": "press", "x": 590, "y": 470}, {"op": "release", "x": 590, "y": 470},
         {"op": "text", "s": "edge"}, {"op": "cancel"}, {"op": "redo"}, {"op": "undo"}]
    )
    S["zoom"] = (
        [{"op": "tool", "t": "rect"}] + drag(100, 100, 200, 160)
        + [{"op": "zoom_by", "f": 1.25}, {"op": "zoom_by", "f": 1.25}] + drag(300, 300, 380, 360)
        + [{"op": "zoom_actual"}, {"op": "zoom_at", "f": 1.15}, {"op": "zoom_at", "f": 1 / 1.15},
           {"op": "zoom_by", "f": 1000.0}, {"op": "zoom_by", "f": 0.001}, {"op": "zoom_fit"}]
        + [{"op": "zoom_by", "f": 1.5}, {"op": "tool", "t": "select"}, {"op": "ctx", "x": 160, "y": 150}]
    )
    S["eyedrop"] = (
        [{"op": "eyedrop", "v": True}, {"op": "press", "x": 50, "y": 70}, {"op": "release", "x": 50, "y": 70},
         {"op": "tool", "t": "rect"}] + drag(100, 100, 200, 200)
        + [{"op": "eyedrop", "v": True}, {"op": "press", "x": 400, "y": 330},
           {"op": "release", "x": 400, "y": 330}, {"op": "eyedrop", "v": True},
           {"op": "press", "x": -20, "y": 30}, {"op": "release", "x": -20, "y": 30}]
    )
    S["crop-export"] = (
        [{"op": "tool", "t": "rect"}] + drag(80, 80, 300, 200)
        + [{"op": "tool", "t": "text"}, {"op": "press", "x": 90, "y": 220}, {"op": "release", "x": 90, "y": 220},
           {"op": "text", "s": "Kept"}, {"op": "commit"}]
        + [{"op": "tool", "t": "blur"}] + drag(250, 150, 330, 260)
        + [{"op": "tool", "t": "crop"}] + drag(60, 50, 360, 300)
        + [{"op": "tool", "t": "crop"}] + drag(40, 40, 700, 600)
        + [{"op": "undo"}]
    )
    # The tools for numbers and texts take hold of one that is there.
    S["own-tool"] = (
        [{"op": "badge", "v": 44}, {"op": "tool", "t": "badge"}] + drag(120, 120, 120, 120) + drag(125, 118, 220, 160)
        + [{"op": "badge", "v": 60}, {"op": "timer"}] + drag(400, 100, 420, 130)
        + [{"op": "tool", "t": "rect"}] + drag(150, 100, 330, 300)
        + [{"op": "tool", "t": "badge"}] + drag(220, 160, 260, 200) + drag(300, 280, 300, 280)
        + [{"op": "tool", "t": "text"}] + drag(60, 380, 60, 380) + [{"op": "text", "s": "Here"}, {"op": "commit"}]
        + drag(70, 390, 200, 350) + [{"op": "font", "v": 44}, {"op": "timer"}] + drag(210, 370, 180, 330)
        + drag(400, 400, 400, 400) + [{"op": "text", "s": "Half"}] + drag(190, 350, 240, 420)
        + [{"op": "undo"}, {"op": "undo"}, {"op": "redo"}]
    )
    thick = []
    for i, (t, w) in enumerate((("line", 10), ("arrow", 14), ("rect", 10), ("circle", 20), ("dblarrow", 5))):
        thick += [{"op": "tool", "t": t}, {"op": "dash", "v": True}, {"op": "width", "v": w}, k("Escape"), {"op": "tool", "t": t}]
        thick += drag(40 + 20 * i, 40 + 85 * i, 480 + 20 * i, 90 + 85 * i)
    S["thick-dashes"] = thick
    hist = [{"op": "tool", "t": "badge"}]
    for i in range(108):
        x = 20 + (i * 37) % 540
        y = 20 + (i * 53) % 420
        hist += [{"op": "press", "x": x, "y": y}, {"op": "release", "x": x, "y": y}]
    hist += [{"op": "undo"}] * 105 + [{"op": "redo"}] * 3
    S["history"] = hist
    return S


TOOLS = ["select", "arrow", "dblarrow", "line", "rect", "circle", "text", "highlight", "badge", "blur", "crop"]
KEYS = ["Escape", "Delete", "Backspace", "Left", "Right", "Up", "Down", "BracketLeft", "BracketRight",
        "1", "4", "0", "V", "A", "R", "O", "T", "S", "B", "C", "H", "L", "D", "Question"]


def fuzz_case(seed, w, h):
    rnd = random.Random(seed)
    ops = []
    for _ in range(rnd.randrange(30, 80)):
        r = rnd.random()
        x = round(rnd.uniform(-20, w + 20), 2)
        y = round(rnd.uniform(-20, h + 20), 2)
        if r < 0.12:
            ops.append({"op": "tool", "t": rnd.choice(TOOLS)})
        elif r < 0.45:
            x2 = round(x + rnd.uniform(-200, 200), 2)
            y2 = round(y + rnd.uniform(-150, 150), 2)
            ops += drag(x, y, x2, y2, steps=rnd.randrange(1, 4), shift=rnd.random() < 0.3,
                        ctrl=rnd.random() < 0.1)
        elif r < 0.55:
            ops.append({"op": "press", "x": x, "y": y, "ctrl": False})
            ops.append({"op": "release", "x": x, "y": y, "shift": False})
        elif r < 0.62:
            ops.append({"op": "dbl", "x": x, "y": y})
        elif r < 0.66:
            ops.append({"op": "ctx", "x": int(x), "y": int(y)})
        elif r < 0.70:
            ops.append(rnd.choice([{"op": "badge", "v": rnd.randrange(16, 101)}, {"op": "font", "v": rnd.randrange(10, 73)},
                                   {"op": "set_color", "hex": "#44cc44"}, {"op": "eyedrop", "v": True}]))
        elif r < 0.78:
            ops.append(k(rnd.choice(KEYS), shift=rnd.random() < 0.2))
        elif r < 0.82:
            ops.append({"op": "text", "s": rnd.choice(["", "a", "Label", "  pad  ", "測試"])})
        elif r < 0.85:
            ops.append({"op": rnd.choice(["commit", "cancel"])})
        elif r < 0.90:
            ops.append({"op": rnd.choice(["undo", "redo", "dup", "delete", "timer", "clear_crop"])})
        elif r < 0.95:
            key = rnd.choice(["color", "width", "dashed", "opacity", "strength"])
            v = {"color": rnd.choice(["#ff4444", "#00bbff", "#000000"]), "width": rnd.randrange(1, 21),
                 "dashed": rnd.random() < 0.5, "opacity": rnd.randrange(10, 101) / 100.0,
                 "strength": rnd.randrange(1, 11)}[key]
            ops.append({"op": "prop", "k": key, "v": v})
        else:
            ops.append({"op": rnd.choice(["zoom_by", "zoom_at"]), "f": rnd.choice([1.25, 0.8, 1.15])})
        if rnd.random() < 0.05:
            ops.append({"op": "move", "x": x, "y": y, "shift": False})
    return ops


# ------------------------------------------------------------------ replay

class Runner:
    def __init__(self, mod, dlg):
        from PySide6.QtCore import QEvent, QPointF, QPoint, Qt
        from PySide6.QtGui import QColor, QMouseEvent, QKeyEvent, QContextMenuEvent
        self.m, self.d = mod, dlg
        self.QEvent, self.QPointF, self.QPoint, self.Qt = QEvent, QPointF, QPoint, Qt
        self.QColor, self.QMouseEvent, self.QKeyEvent = QColor, QMouseEvent, QKeyEvent
        self.QContextMenuEvent = QContextMenuEvent

    def mouse(self, kind, x, y, mods):
        Qt, QE = self.Qt, self.QEvent
        btn = Qt.MouseButton.LeftButton
        buttons = Qt.MouseButton.NoButton if kind == QE.Type.MouseButtonRelease else btn
        p = self.QPointF(float(x), float(y))
        return self.QMouseEvent(kind, p, p, btn, buttons, mods)

    def mods(self, op):
        Qt = self.Qt
        m = Qt.KeyboardModifier.NoModifier
        if op.get("shift"):
            m |= Qt.KeyboardModifier.ShiftModifier
        if op.get("ctrl"):
            m |= Qt.KeyboardModifier.ControlModifier
        if op.get("alt"):
            m |= Qt.KeyboardModifier.AltModifier
        return m

    def key_code(self, name):
        Qt = self.Qt.Key
        table = {"Escape": Qt.Key_Escape, "Question": Qt.Key_Question, "Space": Qt.Key_Space,
                 "Delete": Qt.Key_Delete, "Backspace": Qt.Key_Backspace, "Left": Qt.Key_Left,
                 "Right": Qt.Key_Right, "Up": Qt.Key_Up, "Down": Qt.Key_Down,
                 "BracketLeft": Qt.Key_BracketLeft, "BracketRight": Qt.Key_BracketRight}
        if name in table:
            return table[name]
        if name.isdigit():
            return getattr(Qt, f"Key_{name}")
        return getattr(Qt, f"Key_{name.upper()}")

    @staticmethod
    def slide(slider, v, slot):
        """As if by hand; a slider that stands there already says nothing."""
        if slider.value() == v:
            slot(v)
        else:
            slider.setValue(v)

    def run(self, op):
        d, QE, Qt = self.d, self.QEvent.Type, self.Qt
        c = d._canvas
        o = op["op"]
        if o == "tool":
            d._select_tool(op["t"])
        elif o == "press":
            c.mousePressEvent(self.mouse(QE.MouseButtonPress, op["x"], op["y"], self.mods(op)))
        elif o == "move":
            c.mouseMoveEvent(self.mouse(QE.MouseMove, op["x"], op["y"], self.mods(op)))
        elif o == "release":
            c.mouseReleaseEvent(self.mouse(QE.MouseButtonRelease, op["x"], op["y"], self.mods(op)))
        elif o == "dbl":
            c.mouseDoubleClickEvent(self.mouse(QE.MouseButtonDblClick, op["x"], op["y"], self.mods(op)))
        elif o == "ctx":
            ev = self.QContextMenuEvent(self.QContextMenuEvent.Reason.Mouse, self.QPoint(int(op["x"]), int(op["y"])))
            c.contextMenuEvent(ev)
        elif o == "key":
            ev = self.QKeyEvent(QE.KeyPress, self.key_code(op["k"]), self.mods(op), "", bool(op.get("repeat")))
            d._handle_key(ev)
        elif o == "keyup_space":
            c.keyReleaseEvent(self.QKeyEvent(QE.KeyRelease, Qt.Key.Key_Space, Qt.KeyboardModifier.NoModifier))
        elif o == "text":
            if d._text_edit_active():
                d._text_input.setText(op["s"])
        elif o == "commit":
            d._commit_text_edit()
        elif o == "cancel":
            d._cancel_text_edit()
        elif o == "prop":
            v = op["v"]
            if op["k"] == "color":
                v = self.QColor(v)
            d._set_shape_prop(op["k"], v)
        elif o == "insp_text":
            d._on_inspector_text(op["s"])
        elif o == "font":
            self.slide(d._insp_font, op["v"], d._set_font_size)
        elif o == "badge":
            self.slide(d._insp_size, op["v"], d._set_badge_size)
        elif o == "width":
            d._set_default_width(op["v"])
        elif o == "dash":
            d._on_dash_toggled(op["v"])
        elif o == "set_color":
            d._set_color(self.QColor(op["hex"]))
        elif o == "default_color":
            d._apply_default_color(self.QColor(op["hex"]))
        elif o == "eyedrop":
            d._set_eyedrop(op["v"])
        elif o == "z":
            d._z_selected(op["d"])
        elif o == "dup":
            d._duplicate_selected()
        elif o == "delete":
            d._delete_selected()
        elif o == "undo":
            d._undo()
        elif o == "redo":
            d._redo()
        elif o == "clear":
            d._clear_all()
        elif o == "clear_crop":
            d._clear_crop()
        elif o == "timer":
            if d._nudge_timer.isActive():
                d._nudge_timer.stop()
                d._push_history()
        elif o == "zoom_by":
            d._zoom_by(op["f"])
        elif o == "zoom_actual":
            d._zoom_actual()
        elif o == "zoom_fit":
            d._zoom_fit()
        elif o == "zoom_at":
            d._zoom_at(self.QPointF(10.0, 10.0), op["f"])
        else:
            raise ValueError(o)

    # -------------------------------------------------------------- state

    def shape(self, s):
        out = {}
        for key, v in s.items():
            if isinstance(v, self.QColor):
                out[key] = v.name(self.QColor.NameFormat.HexArgb)
            elif key in FLOAT_KEYS:
                out[key] = float(v)
            elif key in INT_KEYS:
                out[key] = int(v)
            else:
                out[key] = v
        return out

    def cursor_name(self):
        shape = self.d._canvas.cursor().shape()
        return str(shape.name).replace("Cursor", "")

    def state(self):
        d = self.d
        insp = None
        if d._shown_shape() is not None and d.isVisible():
            def value(row, slider):
                return slider.value() if row.isVisible() else None
            insp = {
                "title": d._insp_title.text(), "dims": d._insp_dims.text(),
                "color": d._insp_color_code.text() if d._insp_color_row.isVisible() else None,
                "stroke": value(d._insp_stroke_row, d._insp_stroke),
                "size": value(d._insp_size_row, d._insp_size),
                "strength": value(d._insp_strength_row, d._insp_strength),
                "opacity": value(d._insp_opacity_row, d._insp_opacity),
                "dash": d._insp_dash_dashed.isChecked() if d._insp_dash_row.isVisible() else None,
                "text": [d._insp_text_lbl.text(), d._insp_text_edit.text()]
                if d._insp_text_row.isVisible() else None,
                "font": value(d._insp_font_row, d._insp_font),
            }
        te = None
        if d._text_edit_active():
            te = {"shape_idx": d._text_edit_shape_idx, "img_x": float(d._text_edit_img_x),
                  "img_y": float(d._text_edit_img_y), "text": d._text_input.text()}
        return {
            "shapes": [self.shape(s) for s in d._shapes],
            "drawing": self.shape(d._drawing) if d._drawing else None,
            "crop": {k2: float(v) for k2, v in d._crop.items()} if d._crop else None,
            "selected": d._selected_idx, "tool": d._tool, "color": d._color.name(),
            "line_width": d._line_width, "dashed": d._dashed, "font_size": d._font_size,
            "recent": list(d._recent_colors), "hist_idx": d._hist_idx, "hist_len": len(d._history),
            "timer": d._nudge_timer.isActive(),
            "undo": d._undo_btn.isEnabled(), "redo": d._redo_btn.isEnabled(),
            "drag_mode": d._drag_mode, "space": d._space_down, "eyedrop": d._eyedrop,
            "cursor": self.cursor_name(), "text_edit": te, "insp": insp,
            "zoom": float(d._zoom), "scale": float(d._scale), "disp": [d._disp_w, d._disp_h],
            "size_info": d._size_lbl.text(), "badge_size": d._badge_size,
        }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("out_dir")
    ap.add_argument("--fuzz", type=int, default=40)
    ap.add_argument("--dev", action="store_true")
    ap.add_argument("--only", default="")
    a = ap.parse_args()
    os.makedirs(a.out_dir, exist_ok=True)
    mod, cli = _load_pkg(not a.dev)
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    from PySide6.QtCore import QPoint, Qt
    from PySide6.QtGui import QImage, QPixmap, QRegion
    from PySide6.QtWidgets import QWidget

    images = {"a": (640, 480, 7), "b": (333, 217, 11)}
    paths = {}
    for key, (w, h, seed) in images.items():
        p = os.path.join(a.out_dir, f"img-{key}.png")
        make_image(p, w, h, seed)
        paths[key] = p

    cases = []
    for label, ops in scenarios().items():
        cases.append({"label": label, "image": "a", "fit": 1.0, "ops": ops})
    cases.append({"label": "draw-all-small", "image": "b", "fit": 0.62, "ops": scenarios()["draw-all"]})
    cases.append({"label": "edit-scaled", "image": "a", "fit": 0.5, "ops": scenarios()["edit"]})
    for i in range(a.fuzz):
        img = "a" if i % 3 else "b"
        w, h = images[img][:2]
        fit = [1.0, 0.75, 0.5, 1.0][i % 4]
        cases.append({"label": f"fuzz-{i}", "image": img, "fit": fit,
                      "ops": fuzz_case(1000 + i, w * fit, h * fit)})
    if a.only:
        cases = [c for c in cases if c["label"] in a.only.split(",")]

    out_cases = []
    for case in cases:
        pm = QPixmap.fromImage(QImage(paths[case["image"]]))
        dlg = mod.SnapshotEditorDialog(pm, None)
        dlg.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen, True)
        dlg.show()
        for _ in range(3):
            app.processEvents()
        # The size of the picture is that of the case, and nobody answers.
        dlg._fit_to_view = lambda: None
        dlg._confirm_discard = lambda: True
        dlg._show_shape_menu = lambda _pos: None
        dlg._fit_scale = case["fit"]
        dlg._zoom = 1.0
        dlg._apply_zoom()
        r = Runner(mod, dlg)
        states = []
        ran = []
        for op in case["ops"]:
            op = {**op, "can_pan": dlg._canvas._can_pan()}
            r.run(op)
            ran.append(op)
            states.append(r.state())
            if not dlg.isVisible():   # Escape closed the dialog (reject)
                break
        case["ops"] = ran
        final = r.state()
        # What paintEvent draws, without the open text field over it.
        c = dlg._canvas
        dpr = float(c.devicePixelRatioF())
        shot = QImage(round(c.width() * dpr), round(c.height() * dpr), QImage.Format.Format_ARGB32_Premultiplied)
        shot.setDevicePixelRatio(dpr)
        shot.fill(0)
        c.render(shot, QPoint(), QRegion(), QWidget.RenderFlag.DrawWindowBackground)
        cpath = os.path.join(a.out_dir, f"py-{case['label']}-canvas.png")
        shot.save(cpath)
        epath = os.path.join(a.out_dir, f"py-{case['label']}-export.png")
        dlg._render_final_pixmap().toImage().save(epath)
        out_cases.append({**case, "image_path": paths[case["image"]], "dpr": dpr,
                          "states": states, "final": final})
        dlg._nudge_timer.stop()
        dlg.hide()
        dlg.deleteLater()
        app.processEvents()
    with open(os.path.join(a.out_dir, "py.json"), "w", encoding="utf-8") as fh:
        json.dump({"cases": out_cases}, fh, ensure_ascii=False)
    print(f"{len(out_cases)} cases → {a.out_dir}")
    return 0


if __name__ == "__main__":
    import faulthandler
    faulthandler.dump_traceback_later(600, exit=True)
    rc = main()
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(rc)
