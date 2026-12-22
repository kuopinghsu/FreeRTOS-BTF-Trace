#!/usr/bin/env python3
"""Python reference render of the Snapshot Editor dialog.

Opens ``SnapshotEditorDialog`` on IMAGE under a real ``MainWindow`` (its
theme / fonts / style sheets), optionally replays gesture ops (the
``tools/snapshot_dump.py`` format), then saves ``dlg.grab()`` (the client
area, no native title bar). The Rust viewer renders the same state with
``BTF_VIEWER_TEST_SNAPSHOT=IMAGE`` (+ ``_OPS`` / ``_SIZE`` / ``_FIT``).

    tools/snapshot_render.py IMAGE out.png --rc scratch.rc [--size 1100x700]
        [--fit 1.0] [--ops ops.json] [--geom geom.json] [--shortcuts sc.png]
        [--menu menu.png] [--toast "Copied to clipboard!"] [--dev]
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from notebook_render import _dump_geom  # noqa: E402
from snapshot_dump import Runner  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
PKG = os.path.join(ROOT, "BTFViewer")


def _load_pkg(use_bundle: bool):
    if not use_bundle:
        sys.path.insert(0, PKG)
        from btf_viewer_pkg import mainwindow as mw, cli  # noqa: E402
        return mw, cli
    import importlib.util
    spec = importlib.util.spec_from_file_location(
        "btf_viewer_bundle", os.path.join(PKG, "builds", "btf_viewer.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod, mod


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("out")
    ap.add_argument("--rc", required=True,
                    help="scratch rc for MainWindow (never the user's); its [view] theme picks dark/light")
    ap.add_argument("--size", default="")
    ap.add_argument("--fit", type=float, default=0.0)
    ap.add_argument("--ops", default="")
    ap.add_argument("--geom", default="")
    ap.add_argument("--shortcuts", default="")
    ap.add_argument("--menu", default="")
    ap.add_argument("--toast", default="")
    ap.add_argument("--dev", action="store_true")
    a = ap.parse_args()

    mw, cli = _load_pkg(not a.dev)
    mw._RcSettings.RC_PATH = os.path.abspath(a.rc)
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    from PySide6.QtCore import QPoint
    from PySide6.QtGui import QImage, QPixmap
    win = mw.MainWindow()
    win.show()
    for _ in range(4):
        app.processEvents()
    pm = QPixmap.fromImage(QImage(os.path.abspath(a.image)))
    dlg = mw.SnapshotEditorDialog(pm, win, capture_dpr=1.0)
    if a.fit > 0:
        dlg._fit_scale = a.fit
        dlg._zoom = 1.0
        dlg._apply_zoom()
    if a.size:
        w, h = (int(x) for x in a.size.split("x"))
        dlg.resize(w, h)
    dlg.show()
    for _ in range(8):
        app.processEvents()
    if a.ops:
        r = Runner(mw, dlg)
        for op in json.load(open(a.ops, encoding="utf-8")):
            r.run(op)
            app.processEvents()
    if a.toast:
        dlg._show_status(a.toast)
        dlg._toast_anim.setCurrentTime(dlg._toast_anim.duration())
    for _ in range(8):
        app.processEvents()
    dlg.grab().save(a.out)
    if a.geom:
        _dump_geom(dlg, a.geom)
    if a.shortcuts:
        dlg._toggle_shortcuts()
        for _ in range(8):
            app.processEvents()
        sd = dlg._shortcuts_dlg
        sd.grab().save(a.shortcuts)
        _dump_geom(sd, a.shortcuts + ".json")
        sd.close()
    if a.menu:
        menu = dlg._color_menu
        menu.popup(dlg._color_btn.mapToGlobal(QPoint(0, dlg._color_btn.height())))
        for _ in range(8):
            app.processEvents()
        menu.grab().save(a.menu)
        _dump_geom(menu, a.menu + ".json")
        menu.close()
    print(a.out)
    return 0


if __name__ == "__main__":
    import faulthandler
    faulthandler.dump_traceback_later(240, exit=True)
    rc = main()
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(rc)
