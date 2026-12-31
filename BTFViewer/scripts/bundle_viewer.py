#!/usr/bin/env python3
"""Merge btf_viewer_pkg/ into a single runnable btf_viewer.py for release.

Usage (from BTFViewer/):
    python3 scripts/bundle_viewer.py -o btf_viewer.py
"""
from __future__ import annotations

import argparse
import ast
import re
import stat
import subprocess
import sys
from pathlib import Path
from uuid import uuid4

ROOT = Path(__file__).resolve().parent.parent
PKG = ROOT / "btf_viewer_pkg"
DEFAULT_OUT = ROOT / "builds" / "btf_viewer.py"
MONOLITH = ROOT / "builds" / "btf_viewer.py"

SHEBANG = "#!/usr/bin/env python\n"
GENERATED_BANNER = (
    "# GENERATED — do not edit; edit btf_viewer_pkg/ and run: make -C BTFViewer bundle\n"
)

# Monolith section order for the bundled single file.
BUNDLE_MODULES: list[str] = [
    "config",
    "ui_theme",
    "zip_container",
    "html_report",
    "stats_html",
    "compare_evidence",
    "parser",
    "btf_slice",
    "timeline_util",
    "scene",
    "graphics_items",
    "view",
    "ai_tool_usage",
    "ai_response_flow",
    "ai_case",
    "ai_investigation",
    "ai_planner",
    "ai_causal",
    "ai_tools",
    "ai_mermaid",
    "ai_assistant",
    "rc_secrets",
    "ux_explore",
    "evidence_nav",
    "loading_state",
    "empty_state",
    "disabled_reason",
    "error_format",
    "numeric_format",
    "semantic_colors",
    "analysis_context",
    "cursor_scope",
    "evidence_history",
    "evidence_strength",
    "findings_triage",
    "investigation_findings",
    "investigation_notebook",
    "investigation_ai",
    "ai_evidence_package",
    "evidence_pack",
    "anonymize_export",
    "workspace",
    "staged_traces",
    "stats_symptom_landing",
    "stats",
    "stats_reference",
    "mvvm/base",
    "mvvm/models",
    "mvvm/app_settings",
    "mvvm/stats_vm",
    "mvvm/find_logic",
    "mvvm/tab_viewport",
    "mvvm/trace_tab_vm",
    "mvvm/main_vm",
    "mvvm/bindings",
    "mvvm/__init__",
    "trace_quality",
    "trace_health",
    "verify_rules",
    "perfetto_export",
    "demo_api",
    "demo_inapp",
    "mainwindow",
    "platform",
    "cli",
]

SECTION_MARKERS: dict[str, str] = {
    "config": "# USER CONFIGURATION",
    "parser": "# BTF Parser",
    "timeline_util": "# Timeline Widget",
    "scene": "# Scene",
    "graphics_items": "# Custom graphics items",
    "view": "# Navigator Popup",
    "html_report": "# HTML report chrome",
    "ai_assistant": "# AI Assistant (Ollama)",
    "rc_secrets": "# Encrypted AI API keys in btf_viewer.rc",
    "ux_explore": "# UX explore helpers",
    "evidence_nav": "# Universal Evidence Navigation",
    "loading_state": "# Loading-state UX (Step 3)",
    "empty_state": "# Empty-state messages (Step 3)",
    "ui_theme": "# Shared semantic UI tokens (Modern UX)",
    "disabled_reason": "# Disabled-state prerequisites (Step 3)",
    "error_format": "# User-facing error formatting (Step 3)",
    "numeric_format": "# Numeric presentation (Step 3)",
    "semantic_colors": "# Semantic vs data colors (Step 3)",
    "analysis_context": "# Analysis Context strip",
    "cursor_scope": "# Cursor Scope banner",
    "evidence_history": "# Evidence inspector history",
    "evidence_strength": "# Evidence-strength labels",
    "ai_tool_usage": "# Authoritative AI tool-usage record",
    "ai_response_flow": "# AI response flow — one block per query",
    "findings_triage": "# Findings triage queue",
    "stats_symptom_landing": "# Statistics symptom shortcuts",
    "stats": "# Main Window",
    "mvvm/base": "# MVVM",
    "trace_quality": "# Trace quality metadata",
    "perfetto_export": "# Perfetto export",
    "demo_api": "# Demo HTTP API",
    "demo_inapp": "# In-app demo tour",
    "mainwindow": "# CPU Load Graph",
    "platform": "# Entry point",
    "cli": "# Entry point",
}

MACOS_STDERR_HEADER = """\
# ---------------------------------------------------------------------------
# Suppress harmless stderr noise: macOS TSM / HIToolbox (CapsLock LED,
# NSSoftLinking) and Qt multimedia FFmpeg / PipeWire AAC probe dumps used by
# the in-app demo. Installed from main() after QApplication() — redirecting
# stderr before Qt initialises NSApplication can abort inside
# _RegisterApplication on macOS.
# ---------------------------------------------------------------------------
"""

# Canonical shared imports (merged from monolith header).
SHARED_IMPORTS = """\
import os
import sys
import threading

# --- Headless / GPU-less software-GL fallback -----------------------------
# Runs before the first PySide6 import. On Linux with no DRM render node
# (WSL2, containers, CI, plain SSH) Qt's OpenGL and QtWebEngine's Chromium GPU
# process fail noisily and fall back to software anyway; select software
# rendering up front so the fallback is clean and silent. A real GPU or any
# explicit override is left untouched. This block is duplicated verbatim in
# btf_viewer_pkg/_imports.py and scripts/bundle_viewer.py (SHARED_IMPORTS),
# checked by tests/test_gpu_fallback.py.
if sys.platform.startswith("linux") and not os.environ.get("BTFVIEWER_NO_GL_FALLBACK"):
    try:
        _dri_nodes = os.listdir("/dev/dri")
    except OSError:
        _dri_nodes = []
    if not any(_n.startswith("renderD") for _n in _dri_nodes):
        os.environ.setdefault("LIBGL_ALWAYS_SOFTWARE", "1")
        _have = os.environ.get("QTWEBENGINE_CHROMIUM_FLAGS", "").split()
        for _flag in ("--disable-gpu", "--disable-gpu-compositing"):
            if _flag not in _have:
                _have.append(_flag)
        os.environ["QTWEBENGINE_CHROMIUM_FLAGS"] = " ".join(_have)
        del _have, _flag
    del _dri_nodes

import argparse
import atexit
import base64
import configparser
import csv
import datetime
import functools
import gc
import hashlib
import hmac
import html
from html.parser import HTMLParser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import ssl
import struct
import itertools
import json
import math
import time
import re
import secrets
import getpass
import platform
import shutil
import subprocess
import tempfile
import traceback
import weakref
import signal
import urllib.error
import urllib.parse
import urllib.request
import zlib
import gzip
import bz2
import zipfile
import io
from contextlib import contextmanager
from pathlib import Path
from bisect import bisect_left, bisect_right
from collections import defaultdict
from copy import deepcopy
from operator import attrgetter as _attrgetter
from dataclasses import dataclass, field
from typing import Any, Callable, Dict, Iterable, Iterator, List, NamedTuple, Optional, Sequence, Set, Tuple, Union
import xml.etree.ElementTree as ET

from PySide6.QtCore import (
    QLoggingCategory,
    QBuffer, QByteArray, QDir, QEasingCurve, QEvent, QEventLoop, QIODevice, QLineF, QMimeData,
    QObject, QPoint, QPointF, QRect, QRectF, QSize, Qt, QThread, QTimer, QUrl,
    QPropertyAnimation, QVariantAnimation, Property, Signal, Slot,
)
from PySide6.QtGui import (
    QBrush, QColor, QCursor, QDesktopServices, QDrag, QFont, QFontDatabase, QFontMetrics, QFontMetricsF, QHoverEvent, QIcon, QImage, QKeySequence, QLinearGradient, QMouseEvent, QPainter, QRawFont,
    QPainterPath, QPainterPathStroker, QPalette, QPen, QPixmap, QPolygonF, QRegion, QShortcut, QTextCharFormat, QTextCursor, QTextOption, QTransform, QWheelEvent,
)
from PySide6.QtSvg import QSvgGenerator, QSvgRenderer
# QtWebEngineWidgets must be imported before QApplication is constructed
# (Qt.AA_ShareOpenGLContexts side effect) — see _imports.py for why.
try:
    from PySide6.QtWebEngineWidgets import QWebEngineView
except ImportError:
    QWebEngineView = None
from PySide6.QtWidgets import (
    QApplication, QButtonGroup, QCheckBox, QComboBox, QDialog, QDialogButtonBox,
    QDockWidget, QFileDialog, QFormLayout, QFrame, QGridLayout, QInputDialog,
    QGraphicsEllipseItem, QGraphicsItem, QGraphicsLineItem, QGraphicsOpacityEffect,
    QGraphicsPolygonItem, QGraphicsRectItem, QGraphicsScene, QGraphicsSimpleTextItem, QGraphicsTextItem, QGraphicsView,
    QHBoxLayout, QHeaderView, QLabel, QLineEdit, QListView, QMainWindow, QMenu, QMessageBox, QProgressBar,
    QProgressDialog, QCompleter,
    QListWidget, QListWidgetItem,
    QPushButton, QRadioButton, QScrollArea, QScrollBar, QDoubleSpinBox, QSlider, QSpinBox, QStackedWidget,
    QStyle, QStyleFactory, QStyleOptionGraphicsItem, QAbstractItemView,
    QProxyStyle, QStyledItemDelegate, QTabBar, QTabWidget, QTableWidget, QTableWidgetItem, QToolButton, QToolTip,
    QPlainTextEdit, QTextBrowser, QTextEdit,
    QTreeWidget, QTreeWidgetItem,
    QVBoxLayout, QWidget, QWidgetAction, QSizePolicy, QSplitter, QSplitterHandle, QLayout,
)
"""

FUTURE_IMPORT = re.compile(r"^\s*from\s+__future__\s+import\s+.+$")
RELATIVE_IMPORT = re.compile(
    r"^\s*from\s+\.+[\w.]+\s+import\s+.+$"
    r"|^\s*from\s+\.+[\w.]+\s+import\s+\(.+\)$"
    r"|^\s*from\s+\.(?:_imports|[\w.]+)\s+import\s+.+$"
    r"|^\s*from\s+\.(?:_imports|[\w.]+)\s+import\s+\(.+\)$"
)

def _is_header_import_line(line: str) -> bool:
    stripped = line.strip()
    if not stripped:
        return True
    if FUTURE_IMPORT.match(line) or RELATIVE_IMPORT.match(line):
        return True
    if stripped.startswith("import ") or stripped.startswith("from "):
        return True
    return stripped == "# noqa: F403,F401"

def _import_opens_paren(line: str) -> bool:
    stripped = line.strip()
    if not stripped.startswith(("import ", "from ")):
        return False
    if "(" not in stripped:
        return False
    return not stripped.rstrip().endswith(")")

def _strip_module_preamble(source: str) -> str:
    """Remove module docstring and leading duplicate import block only."""
    lines = source.splitlines(keepends=True)
    i = 0
    while i < len(lines) and not lines[i].strip():
        i += 1
    if i < len(lines) and lines[i].lstrip().startswith(('"""', "'''")):
        quote = '"""' if '"""' in lines[i] else "'''"
        if lines[i].count(quote) >= 2 and lines[i].strip().endswith(quote):
            i += 1
        else:
            i += 1
            while i < len(lines):
                if quote in lines[i]:
                    i += 1
                    break
                i += 1
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        if stripped.startswith("if TYPE_CHECKING:"):
            i += 1
            while i < len(lines) and (not lines[i].strip() or lines[i][0] in " \t"):
                i += 1
            continue
        if not _is_header_import_line(line):
            break
        if _import_opens_paren(line):
            i += 1
            while i < len(lines) and ")" not in lines[i]:
                i += 1
            if i < len(lines):
                i += 1
            continue
        i += 1
    while i < len(lines) and not lines[i].strip():
        i += 1
    return "".join(lines[i:])

_BODY_RELATIVE_IMPORT = re.compile(r"^(\s*)from\s+\.+[\w.]*\s+import\s+(.*)$")


def _relative_import_bindings(clause: str) -> list[tuple[str, str]]:
    """Parse ``import a, b as c`` into ``[(src, dest), ...]`` (no stars)."""
    text = " ".join(clause.replace("(", " ").replace(")", " ").split())
    out: list[tuple[str, str]] = []
    for part in text.split(","):
        part = part.strip()
        if not part or part == "*":
            continue
        if " as " in part:
            src, dst = part.split(" as ", 1)
            src, dst = src.strip(), dst.strip()
        else:
            src = dst = part
        if src and dst:
            out.append((src, dst))
    return out


def _neutralize_body_relative_imports(body: str) -> str:
    """Rewrite function-local ``from .module import x`` for the monolith.

    `_strip_module_preamble` only removes each module's *leading* import
    block; lazy in-function relative imports deeper in a file (used to dodge
    circular imports between package modules) survive into the single-file
    bundle, where the package no longer exists. Those names are already plain
    globals in the flattened file, so each import becomes
    ``name = globals().get("name")`` (preserving ``as`` aliases). Using bare
    ``pass`` left try/except ImportError fallbacks unbound.
    """
    lines = body.splitlines(keepends=True)
    out: list[str] = []
    i = 0
    while i < len(lines):
        m = _BODY_RELATIVE_IMPORT.match(lines[i])
        if not m:
            out.append(lines[i])
            i += 1
            continue
        indent = m.group(1)
        j = i
        clause = m.group(2)
        if _import_opens_paren(lines[i]):
            while j < len(lines) and ")" not in lines[j]:
                j += 1
            if j < len(lines):
                # Append continuation lines after the first "import ".
                for k in range(i + 1, j + 1):
                    clause += " " + lines[k].strip()
        bindings = _relative_import_bindings(clause)
        if not bindings:
            out.append(f"{indent}pass\n")
        else:
            for src, dst in bindings:
                out.append(f'{indent}{dst} = globals().get("{src}")\n')
        i = j + 1
    return "".join(out)

def _git_show_ref(ref: str) -> str | None:
    probe = subprocess.run(
        ["git", "cat-file", "-e", ref],
        cwd=ROOT.parent,
        capture_output=True,
    )
    if probe.returncode != 0:
        return None
    return subprocess.check_output(
        ["git", "show", ref],
        cwd=ROOT.parent,
        text=True,
        encoding="utf-8",  # Windows default codepage (e.g. cp950) can't decode source
    )

def _docstring_source(monolith: Path) -> Path:
    if monolith.is_file():
        head = monolith.read_text(encoding="utf-8")[:120]
        rest = head.split("\n", 1)[1] if head.startswith("#!") and "\n" in head else head
        if not rest.startswith("# GENERATED"):
            return monolith
    for ref in (
        "HEAD:BTFViewer/builds/btf_viewer.py",
        "HEAD:BTFViewer/btf_viewer.py",
    ):
        raw = _git_show_ref(ref)
        if raw is None:
            continue
        cache = ROOT / "scripts" / ".monolith_doc_cache.py"
        cache.write_text(raw, encoding="utf-8")
        return cache
    return monolith

def _strip_bundle_preamble(text: str) -> str:
    """Drop shebang + GENERATED banner so the module docstring can be parsed."""
    lines = text.splitlines(keepends=True)
    i = 0
    if i < len(lines) and lines[i].startswith("#!"):
        i += 1
    if i < len(lines) and lines[i].startswith("# GENERATED"):
        i += 1
    return "".join(lines[i:])

def _read_docstring(monolith: Path) -> str:
    src = _docstring_source(monolith)
    if src.is_file():
        text = _strip_bundle_preamble(src.read_text(encoding="utf-8"))
        # Only its start: the rest may need a newer Python than this one.
        head = re.match(r'\s*""".*?"""', text, re.S)
        doc = ast.get_docstring(ast.parse(head.group(0).lstrip()), clean=False) if head else None
        if doc:
            return f'"""{doc}"""\n\n'
    return '"""\nbtf_viewer.py - BTFViewer: portable BTF trace analysis (PySide6).\n"""\n\n'

def _section_banner(name: str, body: str) -> str:
    marker = SECTION_MARKERS.get(name, name)
    head = body[:400].lower()
    if marker.lstrip("# ").lower() in head:
        return body
    label = marker.lstrip("# ")
    sep = "# " + "=" * 75 + "\n"
    return f"{sep}# {label}\n{sep}\n{body}"

def _split_platform(body: str) -> tuple[str, str]:
    """Return (macOS stderr block, xcb/CLI startup helpers)."""
    key = "_XCB_CURSOR_SONAME"
    idx = body.find(key)
    if idx < 0:
        return body.strip() + "\n\n", ""
    stderr = body[:idx].strip()
    rest = body[idx:].strip()
    if stderr:
        stderr += "\n\n"
    if rest:
        rest += "\n\n"
    return stderr, rest

def _module_path(pkg_dir: Path, name: str) -> Path:
    if name.endswith("/__init__"):
        sub = name[: -len("/__init__")]
        return pkg_dir / sub / "__init__.py"
    parts = name.split("/")
    if len(parts) == 1:
        return pkg_dir / f"{name}.py"
    return pkg_dir.joinpath(*parts).with_suffix(".py")

def _top_level_definitions(source: str) -> dict[str, list[str]]:
    """Each name a module defines at its top level, with the code that does it."""
    found: dict[str, list[str]] = {}

    def visit(statements: list[ast.stmt]) -> None:
        for node in statements:
            names: list[str] = []
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                names = [node.name]
            elif isinstance(node, (ast.Assign, ast.AnnAssign, ast.AugAssign)):
                targets = node.targets if isinstance(node, ast.Assign) else [node.target]
                names = [n.id for target in targets for n in ast.walk(target)
                         if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)]
            else:
                for block in ("body", "orelse", "finalbody"):
                    visit(getattr(node, block, []))
                for handler in getattr(node, "handlers", []):
                    visit(handler.body)
            for name in names:
                found.setdefault(name, []).append(ast.dump(node))

    visit(ast.parse(source).body)
    return found

def name_clashes(sources: dict[str, str]) -> list[str]:
    """Names that two modules define differently.

    All modules share one namespace in the bundle, so the last definition
    would silently replace the others there, but not in the package.
    """
    owners: dict[str, dict[str, list[str]]] = {}
    for module, source in sources.items():
        for name, code in _top_level_definitions(source).items():
            owners.setdefault(name, {})[module] = code
    return [f"{name} ({', '.join(modules)})" for name, modules in sorted(owners.items())
            if any(code != next(iter(modules.values())) for code in modules.values())]

def _check_names(pkg_dir: Path) -> None:
    sources = {}
    for name in BUNDLE_MODULES:
        path = _module_path(pkg_dir, name)
        if path.is_file():
            sources[name] = path.read_text(encoding="utf-8")
    clashes = name_clashes(sources)
    if clashes:
        raise SystemExit("error: different definitions with the same name; "
                         "rename all but one of each:\n  " + "\n  ".join(clashes))

def bundle(pkg_dir: Path, out_path: Path, monolith: Path) -> None:
    _check_names(pkg_dir)
    parts: list[str] = [SHEBANG, GENERATED_BANNER, _read_docstring(monolith)]
    parts.append("from __future__ import annotations\n\n")
    parts.append(SHARED_IMPORTS)
    parts.append("\n")

    platform_raw = (pkg_dir / "platform.py").read_text(encoding="utf-8")
    platform_body = _strip_module_preamble(platform_raw)
    stderr_block, platform_tail = _split_platform(platform_body)
    if stderr_block.strip():
        parts.append(MACOS_STDERR_HEADER)
        parts.append(stderr_block)

    for name in BUNDLE_MODULES:
        if name == "platform":
            if not platform_tail.strip():
                continue
            body = _section_banner(name, platform_tail)
        else:
            mod_path = _module_path(pkg_dir, name)
            if not mod_path.is_file():
                raise SystemExit(f"missing module: {mod_path}")
            raw = mod_path.read_text(encoding="utf-8")
            body = _strip_module_preamble(raw)
            body = _section_banner(name, body)
        body = _neutralize_body_relative_imports(body)
        parts.append(body)
        if not body.endswith("\n"):
            parts.append("\n")

    parts.append("\nif __name__ == \"__main__\":\n    main()\n")
    write_bundle(out_path, "".join(parts))
    print(f"Bundled {len(BUNDLE_MODULES)} module sections -> {out_path}")

def write_bundle(out_path: Path, source: str) -> None:
    """Finish writing the new bundle before replacing the existing script."""
    target = out_path.resolve()
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.parent / f".btf-{uuid4().hex}.tmp"
    output = temporary.open("x", encoding="utf-8", newline="\n")
    try:
        with output:
            output.write(source)
        # Windows chmod only changes the read-only attribute. Keep the
        # temporary file writable so it can be removed if replacement fails.
        if sys.platform != "win32":
            mode = target.stat().st_mode if target.exists() else temporary.stat().st_mode
            temporary.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        temporary.replace(target)
    finally:
        temporary.unlink(missing_ok=True)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("-o", "--output", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--pkg", type=Path, default=PKG)
    ap.add_argument("--monolith-doc", type=Path, default=MONOLITH,
                    help="Source for top-level docstring (existing btf_viewer.py)")
    args = ap.parse_args()
    if not args.pkg.is_dir():
        print(f"error: package not found: {args.pkg}", file=sys.stderr)
        raise SystemExit(1)
    try:
        bundle(args.pkg, args.output, args.monolith_doc)
    except OSError as error:
        path = error.filename or str(args.output)
        detail = f" [WinError {error.winerror}]" if getattr(error, "winerror", None) else ""
        raise SystemExit(f"error building {str(args.output)!r}: {error.strerror}{detail}: {path!r}") from error

if __name__ == "__main__":
    main()
