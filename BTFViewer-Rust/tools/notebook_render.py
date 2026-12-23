#!/usr/bin/env python3
"""Python reference render of the Investigation Notebook dialog.

Builds ``_InvestigationNotebookDialog`` from the inputs the Rust viewer dumped
with ``BTF_VIEWER_TEST_NOTEBOOK_DUMP=dump.json`` (findings, cursor range,
investigation, trace name) so both sides render the same content, then saves
``dlg.grab()`` (the client area, no native title bar).

    tools/notebook_render.py TRACE dump.json out.png [--step evidence]
        --rc scratch.rc [--size 1040x800] [--expand 0] [--select-all]
        [--proposal proposal.json] [--reply step:text-file] [--ai]
        [--form measurement]
"""
import argparse
import importlib.util
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PKG = os.path.join(ROOT, "BTFViewer")


def _load_pkg(use_bundle: bool):
    if not use_bundle:
        sys.path.insert(0, PKG)
        from btf_viewer_pkg import mainwindow as mw, cli  # noqa: E402
        return mw, cli
    spec = importlib.util.spec_from_file_location(
        "btf_viewer_bundle", os.path.join(PKG, "builds", "btf_viewer.py"))
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod  # its dataclasses look there
    spec.loader.exec_module(mod)
    return mod, mod


def _dump_geom(dlg, path):
    from PySide6.QtWidgets import (QWidget, QLabel, QAbstractButton, QPlainTextEdit,
                                   QLineEdit, QTextEdit, QFrame, QScrollBar, QComboBox)
    from PySide6.QtGui import QFontInfo
    from PySide6.QtCore import QPoint
    rows = []
    for w in dlg.findChildren(QWidget):
        if not w.isVisibleTo(dlg) or w.width() <= 0:
            continue
        p = w.mapTo(dlg, QPoint(0, 0))
        text = ""
        if isinstance(w, (QLabel, QAbstractButton, QLineEdit)):
            text = w.text()
        elif isinstance(w, (QPlainTextEdit, QTextEdit)):
            text = w.toPlainText()
        elif isinstance(w, QComboBox):
            text = w.currentText()
        if not text and not isinstance(w, (QFrame, QAbstractButton, QScrollBar,
                                           QPlainTextEdit, QLineEdit, QComboBox)):
            continue
        fi = QFontInfo(w.font())
        rows.append({
            "cls": type(w).__name__, "name": w.objectName(), "text": text,
            "x": p.x(), "y": p.y(), "w": w.width(), "h": w.height(),
            "font": fi.family(), "px": fi.pixelSize(), "bold": fi.bold(),
            "weight": int(fi.weight().value) if hasattr(fi.weight(), "value") else int(fi.weight()),
        })
    with open(path, "w", encoding="utf-8") as fh:
        json.dump(rows, fh, ensure_ascii=False, indent=0)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("dump")
    ap.add_argument("out")
    ap.add_argument("--step", default="")
    ap.add_argument("--size", default="1040x800")
    ap.add_argument("--expand", type=int, default=-1)
    ap.add_argument("--select-all", action="store_true")
    ap.add_argument("--proposal", default="")
    ap.add_argument("--reply", default="")
    ap.add_argument("--ai", action="store_true")
    ap.add_argument("--form", default="")
    ap.add_argument("--rc", required=True,
                    help="scratch rc for MainWindow (never the user's); its [view] theme picks dark/light")
    ap.add_argument("--geom", default="",
                    help="also write every visible widget's geometry / font / text as JSON")
    ap.add_argument("--qss", default="", help="also write the dialog + app style sheets")
    ap.add_argument("--dev", action="store_true",
                    help="import the dev tree instead of builds/btf_viewer.py")
    a = ap.parse_args()

    mw, cli = _load_pkg(not a.dev)
    dump = json.load(open(a.dump, encoding="utf-8"))
    # The real app: MainWindow (its theme / fonts / stylesheets) owns the
    # dialog. Never let it touch the user's rc: point it at a scratch copy.
    mw._RcSettings.RC_PATH = os.path.abspath(a.rc)
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    win = mw.MainWindow()
    win.show()
    for _ in range(4):
        app.processEvents()
    win._open_file(os.path.abspath(a.trace))
    import time
    t0 = time.time()
    while getattr(win, "_trace", None) is None and time.time() - t0 < 60:
        app.processEvents()
        time.sleep(0.02)
    for _ in range(10):
        app.processEvents()
    if win._trace is None:
        print("trace did not load", file=sys.stderr)
        return 1
    rng = dump.get("cursor_range")
    if rng:
        sc = win._view._scene
        sc.clear_cursors()
        for t in rng:
            sc.add_cursor(int(t))
    tab = win._active_tab
    tab._investigation = mw.load_investigation(dump["investigation"])
    tab._notebook_history = mw.push_notebook_state(
        mw.empty_notebook_history(), tab._investigation)
    win._open_investigation_notebook()
    dlg = win._notebook_dlg
    if a.ai:
        dlg._ai_enabled = True
    w, h = (int(x) for x in a.size.split("x"))
    if a.step:
        dlg._select_step(a.step)
    if a.select_all:
        dlg._on_evidence_next_action("select")
    if a.expand >= 0:
        items = dlg._sections()["evidence"]["items"]
        if a.expand < len(items):
            dlg._toggle_evidence_details(str(items[a.expand].get("bookmark_id")))
    if a.form:
        dlg._open_evidence_form(a.form)
    if a.reply:
        step, path = a.reply.split(":", 1)
        dlg.set_last_ai_reply(step, open(path, encoding="utf-8").read())
    if a.proposal:
        dlg.set_ai_proposal(json.load(open(a.proposal, encoding="utf-8")))
    dlg._render()
    dlg.resize(w, h)
    dlg.show()
    for _ in range(8):
        app.processEvents()
    dlg.grab().save(a.out)
    if a.geom:
        _dump_geom(dlg, a.geom)
    if os.environ.get("NB_PROBE"):
        exec(open(os.environ["NB_PROBE"]).read(), {"dlg": dlg, "app": app, "win": win, "mw": mw})
    if a.qss:
        with open(a.qss, "w", encoding="utf-8") as fh:
            fh.write("/* app */\n" + (app.styleSheet() or "") + "\n/* main window */\n"
                     + (win.styleSheet() or "") + "\n/* dialog */\n" + (dlg.styleSheet() or ""))
            from PySide6.QtWidgets import QWidget
            for w in dlg.findChildren(QWidget):
                if w.styleSheet():
                    fh.write(f"\n/* {type(w).__name__} {w.objectName()!r} */\n{w.styleSheet()}")
    print(a.out)
    return 0


if __name__ == "__main__":
    import faulthandler
    # A stuck Qt start-up prints where it hangs instead of hanging forever.
    faulthandler.dump_traceback_later(240, exit=True)
    rc = main()
    sys.stdout.flush()
    sys.stderr.flush()
    # Like the app's own cli.main: skip interpreter finalisation, where
    # PySide6 / shiboken teardown can hang or crash.
    os._exit(rc)
