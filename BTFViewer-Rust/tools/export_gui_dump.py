#!/usr/bin/env python3
"""Python reference for the GUI exports, from the real MainWindow.

Loads TRACE, applies a scripted view state, then runs the app's own Save SVG /
workspace export with the save dialog answered, and grabs `_ExportDialog`.

    tools/export_gui_dump.py TRACE OUTDIR --rc scratch.rc [--state state.json]
        [--size 1500x900] [--only svg,workspace,dialog]

state.json (all optional): {"cursors": [ns…], "marks": [{"ns","label","type"}…],
"view": "task"|"core", "zoom": [lo, hi], "find": "…", "find_mode": "exact",
"lock": merge-key, "filter": "…", "grid": bool, "cpu": bool,
"investigation": {…}, "ai_case": {…}}
Writes view.svg, ws-embed.btfw, ws-ref.btfw, ws-anon.btfw, dialog-*.png,
dialog.json (widget geometry) and geom.json (viewport size).
"""
import argparse
import json
import os
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from notebook_render import _dump_geom, _load_pkg  # noqa: E402


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("out")
    ap.add_argument("--rc", required=True, help="scratch rc (never the user's)")
    ap.add_argument("--state", default="")
    ap.add_argument("--size", default="1500x900")
    ap.add_argument("--only", default="svg,workspace,dialog")
    ap.add_argument("--open", default="", help="also open this .btfw and write its session payload to reopened.json")
    a = ap.parse_args()
    only = set(a.only.split(","))
    st = json.load(open(a.state, encoding="utf-8")) if a.state else {}
    os.makedirs(a.out, exist_ok=True)

    mw, cli = _load_pkg(True)
    mw._RcSettings.RC_PATH = os.path.abspath(a.rc)
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    from PySide6.QtWidgets import QFileDialog, QMessageBox

    # No modal box may wait for a click.
    for kind in ("information", "warning", "critical"):
        setattr(QMessageBox, kind, staticmethod(lambda *x, k=kind: print("BOX", k, x[1:3], file=sys.stderr)))

    win = mw.MainWindow()
    w, h = (int(x) for x in a.size.split("x"))
    win.resize(w, h)
    win.show()

    def pump(n=10):
        for _ in range(n):
            app.processEvents()

    def wait_trace(path):
        t0 = time.time()
        while time.time() - t0 < 60:
            app.processEvents()
            t = win._active_tab
            if win._trace is not None and t is not None and os.path.basename(t.path) == os.path.basename(path):
                break
            time.sleep(0.02)
        pump(20)

    pump(4)
    win._open_file(os.path.abspath(a.trace))
    wait_trace(a.trace)
    if win._trace is None:
        print("trace did not load", file=sys.stderr)
        return 1
    # A saved per-trace view would leak into the reference.
    sc = win._view._scene
    if "view" in st:
        win._set_view_mode(st["view"])
    if "grid" in st:
        win._set_show_grid(bool(st["grid"]), persist=False)
    if "zoom" in st:
        lo, hi = st["zoom"]
        win._view._fit_mode = False
        sc.zoom_to_range(int(lo), int(hi), max(win._view.viewport().rect().width(), 100))
        win._view.zoom_changed.emit(sc.timescale_per_px)
    pump(20)
    sc.clear_cursors()
    for t in st.get("cursors", []):
        sc.add_cursor(int(t))
    win._view.cursors_changed.emit(sc.cursor_times())
    win._bookmarks.clear()
    win._annotations.clear()
    win._mark_next_id = 1
    for m in st.get("marks", []):
        if m["type"] == "annotation":
            win._annotations.append(mw.TraceAnnotation(id=win._mark_next_id, ns=int(m["ns"]), note=m["label"]))
        else:
            win._bookmarks.append(mw.TraceBookmark(id=win._mark_next_id, ns=int(m["ns"]), label=m["label"]))
        win._mark_next_id += 1
    win._rebuild_bookmark_list()
    win._rebuild_annotation_list()
    if st.get("filter"):
        win._legend.set_filter_text(st["filter"])
        win._capture_legend_filters_to_scene(sc)
        sc.rebuild()
    if st.get("lock"):
        sc.set_highlighted_task(st["lock"], locked=True)
    if st.get("find"):
        win._find_mode_combo.setCurrentIndex(mw._PORTABLE_FIND_MODES.index(st.get("find_mode", "contains")))
        win._find_input.setText(st["find"])
        win._recompute_find_hits()
    tab = win._active_tab
    if st.get("investigation"):
        tab._investigation = mw.load_investigation(st["investigation"])
        win._stats_panel._export_investigation = tab._investigation
    if st.get("ai_case"):
        print("ai case restored:", win._ai_panel.restore_workspace_ai_case(st["ai_case"]))
    for _ in range(40):
        app.processEvents()
        time.sleep(0.01)
    vp = win._view.viewport().rect()
    json.dump({"vp_w": vp.width(), "vp_h": vp.height(), "label_w": sc._label_width,
               "cpu_w": win._cpu_load_graph.width(), "cpu_h": win._cpu_load_graph.height(),
               "cpu": bool(win._show_cpu_load and win._cpu_load_scroll.isVisible()),
               "tpp": sc.timescale_per_px}, open(os.path.join(a.out, "geom.json"), "w"))

    target = {"p": ""}
    asked = []

    def answer(_parent, title, name, filt="", *x, **k):
        asked.append([title, name, filt])
        return target["p"], filt
    QFileDialog.getSaveFileName = staticmethod(answer)

    def run(name, fn):
        target["p"] = os.path.join(os.path.abspath(a.out), name)
        fn()
        pump(3)
        asked[-1].append(win.statusBar().currentMessage())

    if "svg" in only:
        run("view.svg", win._on_save_svg)
        win._view.grab().save(os.path.join(a.out, "view.png"))
    if "workspace" in only:
        run("ws-embed.btfw", lambda: win._run_workspace_export(True))
        run("ws-ref.btfw", lambda: win._run_workspace_export(False))
        run("ws-anon.btfw", lambda: win._run_workspace_export(True, anonymize=True))
        run("pf-view.json", lambda: win._run_perfetto_export("viewport"))
        if len(st.get("cursors", [])) >= 2:
            run("slice.btf", win._on_export_btf_slice)
    json.dump(asked, open(os.path.join(a.out, "asked.json"), "w"), ensure_ascii=False, indent=1)
    if "dialog" in only:
        for has_range in (False, True):
            dlg = mw._ExportDialog(
                win, has_range=has_range,
                format_ns=lambda ns: mw._format_time(int(ns), win._trace.time_scale, decimals=win._time_decimals_val),
                cursor_range=win._notebook_cursor_range() if has_range else None,
                has_findings=True, has_investigation=has_range)
            pages = [("workspace", dlg._rb_workspace), ("perfetto", dlg._rb_perfetto)]
            if has_range:
                pages.append(("btf-slice", dlg._rb_slice))
            dlg.show()
            for name, rb in pages:
                rb.setChecked(True)
                pump(6)
                tag = f"{name}{'-range' if has_range else ''}"
                dlg.grab().save(os.path.join(a.out, f"dialog-{tag}.png"))
                _dump_geom(dlg, os.path.join(a.out, f"dialog-{tag}.json"))
            dlg.close()
    if a.open:
        before = win._active_tab
        win._open_file(os.path.abspath(a.open))
        t0 = time.time()
        while time.time() - t0 < 60 and (win._active_tab is before or win._pending_workspace is not None):
            app.processEvents()
            time.sleep(0.02)
        pump(30)
        json.dump({"status": win.statusBar().currentMessage(), "payload": win._build_portable_session_payload(),
                   "investigation": win._active_tab._investigation, "ai_case": win._ai_panel.workspace_ai_case()},
                  open(os.path.join(a.out, "reopened.json"), "w"), indent=1)
    print(a.out)
    return 0


if __name__ == "__main__":
    import faulthandler
    faulthandler.dump_traceback_later(240, exit=True)
    rc = main()
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(rc)
