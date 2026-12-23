#!/usr/bin/env python3
"""Python reference render of the guided demo's control bar and captions.

Opens the real ``MainWindow`` on TRACE, shows the demo bar and one caption
after the other (no demo runs, nothing is played), and writes what
``QWidget.grab()`` gives plus the widget geometry.

    tools/demo_render.py TRACE OUTDIR --rc scratch.rc [--size 1600x1000]
"""
import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PKG = os.path.join(os.path.dirname(os.path.dirname(HERE)), "BTFViewer")
CAPTIONS = [
    "Open File",
    "Welcome to BTFViewer Demo",
    "Span: 2.521 s / Tasks: 163 / Cores: 8",
    "Try it yourself: open the demo_8cores folder (or the .btfw package) in BTFViewer",
    "歡迎使用 BTFViewer 示範",
    "A caption that is long enough to need several lines, because the tour has a lot to say about the "
    "timeline, the statistics on the right, the heatmap, the notebook and the settings of this program.",
]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("out")
    ap.add_argument("--rc", required=True, help="scratch rc for MainWindow (never the user's)")
    ap.add_argument("--size", default="1600x1000")
    a = ap.parse_args()
    spec = importlib.util.spec_from_file_location("btf_viewer_bundle", os.path.join(PKG, "builds", "btf_viewer.py"))
    mw = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mw  # its dataclasses look there
    spec.loader.exec_module(mw)
    mw._RcSettings.RC_PATH = os.path.abspath(a.rc)
    mw._platform_preflight()
    app = mw._bootstrap_qt_app()
    from PySide6.QtCore import QPoint
    from PySide6.QtTest import QTest
    win = mw.MainWindow()
    win.resize(*map(int, a.size.split("x")))
    win.show()
    win._open_file(os.path.abspath(a.trace))
    for _ in range(600):
        QTest.qWait(20)
        if win._trace is not None and not win._load_in_progress:
            break
    os.makedirs(a.out, exist_ok=True)
    geom = {"window": [win.width(), win.height()]}

    def rect(w, top):
        p = w.mapTo(top, QPoint(0, 0))
        return [p.x(), p.y(), w.width(), w.height()]

    b = win._demo_status_banner
    b.set_languages([{"id": "en", "label": "English"}, {"id": "zh-tw", "label": "中文"}], "en")
    b.set_status("Demo: 3/24 — Timeline basics")
    b.set_nav({"canPrev": True, "canNext": True})
    b.set_armed(True)
    b.setVisible(True)
    QTest.qWait(150)
    host = win._central_host
    geom["host"] = rect(host, win)
    geom["banner"] = {k: rect(w, host) for k, w in {
        "bar": b, "prev": b._btn_prev, "pause": b._btn_pause, "next": b._btn_next, "status": b._status,
        "wrap": b._lang_wrap, "combo": b._lang, "hint": b._hint}.items()}
    b.grab().save(os.path.join(a.out, "banner.png"))
    # In the window, where a plain QWidget does not paint its style sheet's background.
    win.grab().copy(0, 0, *(int(v * win.devicePixelRatio()) for v in (win.width(), 120))).save(os.path.join(a.out, "window_top.png"))
    b.set_paused(True)
    b.set_armed(False)
    QTest.qWait(80)
    geom["paused"] = {"hint": rect(b._hint, host), "status": rect(b._status, host)}
    b.grab().save(os.path.join(a.out, "banner_paused.png"))
    ov = mw.DemoMessageOverlay(host)
    ov.raise_()
    geom["captions"] = []
    for i, text in enumerate(CAPTIONS):
        ov.show_message(text)
        QTest.qWait(30)
        geom["captions"].append({"text": text, "card": rect(ov._card, host), "label": rect(ov._label, host)})
        host.grab().save(os.path.join(a.out, f"caption{i}.png"))
        ov.clear_message(animate=False)
    json.dump(geom, open(os.path.join(a.out, "geom.json"), "w"), ensure_ascii=False, indent=1)
    print(json.dumps(geom, ensure_ascii=False))
    win.close()
    return 0


if __name__ == "__main__":
    code = main()
    sys.stdout.flush()
    os._exit(code)
