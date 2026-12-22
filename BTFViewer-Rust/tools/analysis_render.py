#!/usr/bin/env python3
"""Python reference render of the Analysis Findings window.

Opens the real ``MainWindow`` on TRACE, opens the window and grabs it after
each action of ``--script`` (a JSON list), with the geometry of its widgets.

    tools/analysis_render.py TRACE OUTDIR --rc scratch.rc [--script actions.json]

Actions: {"cursors": [0.2, 0.45], "limit": true}, {"open": true},
{"queue": "open|done|dismissed"}, {"filter": ["severity", "warning"]},
{"sort": "title"}, {"group": false}, {"select": 3}, {"click": 0} (list rows),
{"do": "done|dismiss|scope|evidence|statistics|recalc"}, {"shot": "name"},
{"menu": "ask|explain|more|severity|evidence|category|sort", "shot": "name"}.
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from notebook_render import _dump_geom, _load_pkg  # noqa: E402

DEFAULT = [{"open": True}, {"shot": "open"}]


def _grab_menu(mw, dlg, name, path):
    """The pull-down called *name*, as a picture and its rows' rectangles."""
    if name in ("ask", "more", "explain"):
        text = "More" if name == "more" else "Ask AI"
        menu = next(b for b in dlg.findChildren(mw.QToolButton) if b.text().startswith(text)).menu()
        if name == "explain":
            menu = next(a.menu() for a in menu.actions() if a.menu())
        menu.ensurePolished()
        menu.adjustSize()
        box = None
    else:
        box = {"severity": dlg._sev_combo, "evidence": dlg._ev_combo, "category": dlg._cat_combo, "sort": dlg._sort_combo}[name]
        box.showPopup()
        menu = box._popup_menu
    menu.grab().save(path + ".png")
    rows = [[a.text()] + list(menu.actionGeometry(a).getRect()) for a in menu.actions()]
    json.dump({"size": [menu.width(), menu.height()], "rows": rows}, open(path + ".menu.json", "w"), ensure_ascii=False)
    if box is not None:
        box.hidePopup()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("out")
    ap.add_argument("--rc", required=True, help="scratch rc for MainWindow (never the user's)")
    ap.add_argument("--script", default="")
    a = ap.parse_args()
    mw, cli = _load_pkg(True)
    mw._RcSettings.RC_PATH = os.path.abspath(a.rc)
    cli._platform_preflight()
    app = cli._bootstrap_qt_app()
    from PySide6.QtTest import QTest
    # A box would wait for an answer that never comes.
    mw.QInputDialog.getText = staticmethod(lambda *_a, **k: (k.get("text", ""), True))
    win = mw.MainWindow()
    win.resize(1600, 1000)
    win.show()
    win._open_file(os.path.abspath(a.trace))
    for _ in range(900):
        QTest.qWait(20)
        if win._trace is not None and not win._load_in_progress:
            break
    os.makedirs(a.out, exist_ok=True)
    state = []
    for act in json.load(open(a.script)) if a.script else DEFAULT:
        dlg = win._analysis_findings_dlg if hasattr(win, "_analysis_findings_dlg") else None
        if "cursors" in act:
            sc, tr = win._view._scene, win._trace
            sc.clear_cursors()
            for f in act["cursors"]:
                sc.add_cursor(int(tr.time_min + f * (tr.time_max - tr.time_min)))
            win._view.cursors_changed.emit(sc.cursor_times())
            win._stats_panel._scope_to_cursors = bool(act.get("limit"))
        if act.get("open"):
            win._open_analysis_findings()
        if "queue" in act:
            dlg._set_queue(act["queue"])
        if "filter" in act:
            box = {"severity": dlg._sev_combo, "evidence": dlg._ev_combo, "category": dlg._cat_combo}[act["filter"][0]]
            box.setCurrentIndex(max(0, box.findData(act["filter"][1])))
        if "sort" in act:
            dlg._sort_combo.setCurrentIndex(dlg._sort_combo.findData(act["sort"]))
        if "group" in act:
            dlg._group_chk.setChecked(act["group"])
        if "select" in act:
            dlg._list_w.setCurrentRow(act["select"])
        if "click" in act:
            dlg._on_list_item_clicked(dlg._list_w.item(act["click"]))
        if "do" in act:
            {"done": dlg._toggle_done, "dismiss": dlg._toggle_dismiss, "scope": dlg._apply_recommended_scope,
             "evidence": dlg._show_evidence_selected, "statistics": dlg._open_statistics,
             "recalc": dlg._recalculate_context}[act["do"]]()
        QTest.qWait(80)
        if "menu" in act:
            _grab_menu(mw, dlg, act["menu"], os.path.join(a.out, act["shot"]))
        elif "shot" in act:
            dlg = win._analysis_findings_dlg
            dlg.grab().save(os.path.join(a.out, act["shot"] + ".png"))
            _dump_geom(dlg, os.path.join(a.out, act["shot"] + ".geo.json"))
            rows = [dlg._list_w.item(i) for i in range(dlg._list_w.count())]
            r = [dlg._list_w.visualItemRect(i) for i in rows]
            state.append({"shot": act["shot"], "title": dlg.windowTitle(), "size": [dlg.width(), dlg.height()],
                          "split": dlg._split.sizes(), "rows": [[x.x(), x.y(), x.width(), x.height()] for x in r],
                          "ids": [str(i.data(mw.Qt.ItemDataRole.UserRole) or "") for i in rows],
                          "current": dlg._list_w.currentRow(), "status": win.statusBar().currentMessage(),
                          "cursors": [int(t) for t in win._view._scene.cursor_times()]})
    json.dump(state, open(os.path.join(a.out, "state.json"), "w"), ensure_ascii=False, indent=1)
    win.close()
    return 0


if __name__ == "__main__":
    code = main()
    sys.stdout.flush()
    os._exit(code)
