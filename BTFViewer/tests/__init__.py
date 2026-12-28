# BTFViewer characterization tests (stdlib unittest + PySide6 offscreen).
from __future__ import annotations

import os
import sys
import tempfile

# No test reads or writes the settings of the person who runs it. "make test"
# sets the variable too, for modules that are loaded before this one.
os.environ["BTF_VIEWER_RC"] = os.path.join(
    tempfile.mkdtemp(prefix="btf_viewer_tests_"), "btf_viewer.rc")
if "btf_viewer_pkg.stats" in sys.modules:
    sys.modules["btf_viewer_pkg.stats"]._RcSettings.RC_PATH = os.environ["BTF_VIEWER_RC"]

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
# Offscreen QPA emits harmless font-alias and propagateSizeHints noise.
os.environ.setdefault(
    "QT_LOGGING_RULES",
    "qt.qpa.fonts.warning=false;qt.qpa.offscreen.warning=false",
)
if sys.platform == "win32":
    from btf_viewer_pkg.platform import _find_windows_fonts

    _find_windows_fonts()


def without_app_style(test) -> None:
    """Take away the stylesheet that a window of an earlier test gave the app,
    until *test* is over: its text size goes before that of a widget."""
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance()
    test.addCleanup(app.setStyleSheet, app.styleSheet())
    app.setStyleSheet("")


def destroy_qt_widget(widget) -> None:
    """Close a QWidget test fixture and free its C++ object.

    Same reasons as ``destroy_main_window``: ``close()`` only hides, and
    ``deleteLater()`` needs a real event-loop tick. Use this for AI panels
    and other top-level widgets that would otherwise stay registered with
    ``QApplication`` and get re-polished by later ``app.setStyleSheet()``.
    """
    from PySide6.QtCore import QTimer
    from PySide6.QtWidgets import QApplication

    try:
        widget.close()
    except RuntimeError:
        return
    try:
        widget.deleteLater()
    except RuntimeError:
        return
    app = QApplication.instance()
    if app is not None:
        QTimer.singleShot(0, app.quit)
        app.exec()


def destroy_main_window(win) -> None:
    """Close a MainWindow test fixture and actually free its C++ object.

    MainWindow never sets ``WA_DeleteOnClose`` (a single-window desktop app
    doesn't need it), so plain ``close()`` only hides the window — its whole
    widget tree stays alive and registered with ``QApplication`` for the
    rest of the process. Each GUI test builds a fresh MainWindow in the
    *same* process, and every one left behind makes every later
    ``app.setStyleSheet()``/``setPalette()`` call (theme apply, run from
    every ``MainWindow.__init__``) re-polish that dead tree too — this
    snowballs the suite's wall-clock time as more GUI tests run.

    ``deleteLater()`` alone does not free it either: PySide/Qt only runs
    deferred deletion during a genuine event-loop tick, not a bare
    ``processEvents()`` call, so pump one via a short ``app.exec()``.
    """
    destroy_qt_widget(win)


def reap_qt_widgets() -> None:
    """Close leftover top-level widgets from earlier tests in this process."""
    from PySide6.QtCore import QTimer
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance()
    if app is None:
        return
    leftover = False
    app.setQuitOnLastWindowClosed(False)
    for w in list(app.topLevelWidgets()):
        try:
            w.close()
            w.deleteLater()
            leftover = True
        except RuntimeError:
            pass
    if leftover:
        QTimer.singleShot(0, app.quit)
        app.exec()
