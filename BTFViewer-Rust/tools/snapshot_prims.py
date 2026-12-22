#!/usr/bin/env python3
"""Paint primitive lists with QPainter (white QImage, antialiased) for the
cosmetic-stroker / raster parity probe: tools/snapshot_prims.py OUT_DIR"""
import json
import os
import random
import sys

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QBrush, QColor, QImage, QPainter, QPen, QPolygonF
from PySide6.QtWidgets import QApplication


def cases():
    rnd = random.Random(5)
    out = []
    # 1 px lines in every direction, caps, sub-pixel endpoints
    items = []
    for i in range(24):
        x1, y1 = rnd.uniform(5, 195), rnd.uniform(5, 145)
        x2, y2 = rnd.uniform(5, 195), rnd.uniform(5, 145)
        items.append({"kind": "line", "pts": [[x1, y1], [x2, y2]], "width": 1, "color": "#cc2244",
                      "cap": rnd.choice(["round", "square"])})
    out.append({"w": 200, "h": 150, "scale": 1.0, "items": items})
    # arrow-head polygons (brush + 1 px pen), rects, ellipses
    items = []
    for i in range(10):
        cx, cy = rnd.uniform(20, 180), rnd.uniform(20, 130)
        a = rnd.uniform(-3.1, 3.1)
        import math
        L = rnd.uniform(10, 24)
        pts = [[cx, cy], [cx - L * math.cos(a - math.pi / 6), cy - L * math.sin(a - math.pi / 6)],
               [cx - L * math.cos(a + math.pi / 6), cy - L * math.sin(a + math.pi / 6)]]
        items.append({"kind": "polygon", "pts": pts, "width": 1, "color": "#2255cc", "brush": "#2255cc"})
    for i in range(4):
        items.append({"kind": "rect", "x": rnd.uniform(5, 100), "y": rnd.uniform(5, 80),
                      "w": rnd.uniform(5, 90), "h": rnd.uniform(5, 60), "width": 1, "color": "#118833"})
        items.append({"kind": "ellipse", "x": rnd.uniform(5, 100), "y": rnd.uniform(5, 80),
                      "w": rnd.uniform(5, 90), "h": rnd.uniform(5, 60), "width": 1, "color": "#aa6600",
                      "cap": "round"})
    out.append({"w": 200, "h": 150, "scale": 1.0, "items": items})
    # dashed 1 px lines / rects / ellipses
    items = []
    for i in range(10):
        x1, y1 = rnd.uniform(5, 195), rnd.uniform(5, 145)
        x2, y2 = rnd.uniform(5, 195), rnd.uniform(5, 145)
        items.append({"kind": "line", "pts": [[x1, y1], [x2, y2]], "width": 1, "color": "#000000",
                      "cap": "round", "dash": [20, 10]})
    items.append({"kind": "rect", "x": 20.5, "y": 30.25, "w": 120, "h": 70, "width": 1, "color": "#7700aa",
                  "dash": [20, 10]})
    items.append({"kind": "ellipse", "x": 40, "y": 20, "w": 100, "h": 90, "width": 1, "color": "#007799",
                  "cap": "round", "dash": [20, 10]})
    out.append({"w": 200, "h": 150, "scale": 1.0, "items": items})
    # half-transparent hairlines at txscale 0.5 (zoomed-out canvas)
    items = [{"kind": "line", "pts": [[10, 10], [380, 250]], "width": 1, "color": "#ff0000", "cap": "round"},
             {"kind": "rect", "x": 30, "y": 40, "w": 200, "h": 150, "width": 2, "color": "#0000ff"},
             {"kind": "ellipse", "x": 100, "y": 60, "w": 220, "h": 200, "width": 1, "color": "#00aa00", "cap": "round"}]
    out.append({"w": 200, "h": 150, "scale": 0.5, "items": items})
    # thick strokes for reference (QStroker path)
    items = [{"kind": "line", "pts": [[10, 20], [190, 60]], "width": 5, "color": "#ff4444", "cap": "round"},
             {"kind": "ellipse", "x": 30, "y": 70, "w": 120, "h": 70, "width": 3, "color": "#44cc44", "cap": "round"},
             {"kind": "rect", "x": 20, "y": 10, "w": 160, "h": 120, "width": 3, "color": "#4444ff"}]
    out.append({"w": 200, "h": 150, "scale": 1.0, "items": items})
    return out


def main():
    out_dir = sys.argv[1]
    os.makedirs(out_dir, exist_ok=True)
    app = QApplication([])
    cs = cases()
    for i, c in enumerate(cs):
        img = QImage(c["w"], c["h"], QImage.Format.Format_ARGB32_Premultiplied)
        img.fill(QColor(255, 255, 255))
        p = QPainter(img)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.scale(c["scale"], c["scale"])
        for it in c["items"]:
            pen = QPen(QColor(it["color"]), it["width"], Qt.PenStyle.SolidLine)
            if it.get("cap") == "round":
                pen.setCapStyle(Qt.PenCapStyle.RoundCap)
                pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
            if it.get("dash"):
                pen.setDashPattern(it["dash"])
            p.setPen(pen)
            p.setBrush(QBrush(QColor(it["brush"])) if it.get("brush") else Qt.BrushStyle.NoBrush)
            k = it["kind"]
            if k == "line":
                (x1, y1), (x2, y2) = it["pts"]
                p.drawLine(QPointF(x1, y1), QPointF(x2, y2))
            elif k == "polygon":
                p.drawPolygon(QPolygonF([QPointF(x, y) for x, y in it["pts"]]))
            elif k == "rect":
                p.drawRect(QRectF(it["x"], it["y"], it["w"], it["h"]))
            elif k == "ellipse":
                p.drawEllipse(QRectF(it["x"], it["y"], it["w"], it["h"]))
        p.end()
        img.save(os.path.join(out_dir, f"py-prim-{i}.png"))
    with open(os.path.join(out_dir, "prims.json"), "w") as fh:
        json.dump({"cases": cs}, fh)
    print(len(cs), "prim cases")
    sys.stdout.flush()


if __name__ == "__main__":
    main()
    os._exit(0)
