"""BTF Viewer — config module (source). Do not edit btf_viewer.py; run make bundle."""
from __future__ import annotations

from ._imports import *  # noqa: F403,F401

# ===========================================================================
# USER CONFIGURATION
# Edit the values in this section to customise the viewer.
# Everything else in the file is internal implementation detail.
# ===========================================================================

# ---- Fonts ----------------------------------------------------------------
# Text sizes are pixels, as in the Rust app (theme.rs): they mean the same on
# every platform. Both can be changed in Settings › Appearance › Text size.
FONT_SIZE                = 12   # Timeline labels: names of tasks and cores.
UI_FONT_SIZE: int        = 13   # Interface: menus, panels, dialogs and lists.
# The stops of the text size sliders: so many times the usual size.
TEXT_SCALES              = (0.9, 1, 1.1, 1.2, 1.5)
TEXT_SIZES               = (9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28)  # to pick from a list
UI_FONT_PX_MIN           = 9
UI_FONT_PX_MAX           = 28
_ui_font_env = os.environ.get("BTF_UI_FONT_PX", "").strip()
if _ui_font_env.isdigit() and int(_ui_font_env) > 0:
    UI_FONT_SIZE = max(UI_FONT_PX_MIN, min(int(_ui_font_env), UI_FONT_PX_MAX))


def _scaled_px(usual: int, scale: float) -> int:
    """*usual* pixels made larger or smaller, in whole pixels."""
    return int(usual * scale + 0.5)


def _icon_px(usual: int, px: int) -> int:
    """The size of an icon beside text of *px*: it grows less than the text."""
    return int(usual * (1 + (px / UI_FONT_SIZE - 1) * 0.6) + 0.5)


def _clamp_ui_font_px(size: Any, usual: int = UI_FONT_SIZE) -> int:
    """*size* as a text size of the settings; *usual* when it is not one."""
    try:
        px = int(round(float(size)))
    except (TypeError, ValueError, OverflowError):
        return usual
    return max(UI_FONT_PX_MIN, min(px, UI_FONT_PX_MAX))


def _saved_font_px(rc: Any, key: str, old_key: str, usual: int) -> int:
    """A text size of the settings file.

    *old_key* held points (8 unless changed). Such a size is taken over a
    little larger, as the usual size also is (Rust: ``saved_font_px``).
    """
    old = rc.get_int("view", old_key, 8)
    start = usual if old == 8 else max(6, round(11 * old / 8)) + usual - 11
    return _clamp_ui_font_px(rc.get_float("view", key, float(start)), usual)


# Hangul probe — system Latin faces (DejaVu/Segoe) often lack these glyphs on
# Linux/WSL, so AI language labels like "Korean (한국어)" render as tofu.
_CJK_PROBE = "한"
_CJK_FONTS_ENSURED = False
# Prefer faces that cover Hangul (and usually other CJK) for UI/AI text.
_CJK_FAMILY_PREFERENCE: tuple[str, ...] = (
    "Malgun Gothic",
    "Apple SD Gothic Neo",
    "Noto Sans CJK KR",
    "Noto Sans KR",
    "NanumGothic",
    "Nanum Gothic",
    "Noto Sans CJK JP",
    "Yu Gothic UI",
    "Yu Gothic",
    "Hiragino Sans",
    "Noto Sans CJK SC",
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "Noto Sans CJK TC",
    "PingFang SC",
    "PingFang TC",
    "Noto Sans TC",
)
# Register host/OS fonts when fontconfig does not expose them (common on WSL).
_CJK_FONT_FILE_CANDIDATES: tuple[str, ...] = (
    "/mnt/c/Windows/Fonts/malgun.ttf",
    "/mnt/c/Windows/Fonts/malgunbd.ttf",
    "/mnt/c/Windows/Fonts/msyh.ttc",
    "/mnt/c/Windows/Fonts/msyhbd.ttc",
    "/mnt/c/Windows/Fonts/YuGothR.ttc",
    "/mnt/c/Windows/Fonts/YuGothM.ttc",
    "/mnt/c/Windows/Fonts/msgothic.ttc",
    "/mnt/c/Windows/Fonts/NotoSansTC-VF.ttf",
    "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
    "/usr/share/fonts/truetype/nanum/NanumBarunGothic.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJKkr-Regular.otf",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
)


def _ensure_cjk_application_fonts() -> None:
    """Load CJK faces into Qt when the OS font list omits Hangul coverage."""
    global _CJK_FONTS_ENSURED
    if _CJK_FONTS_ENSURED:
        return
    if QApplication.instance() is None:
        return
    _CJK_FONTS_ENSURED = True
    available = set(QFontDatabase.families())
    # Already have a Hangul-capable face — nothing to register.
    for cand in _CJK_FAMILY_PREFERENCE:
        if cand in available and _font_family_covers(cand, _CJK_PROBE):
            return
    for path in _CJK_FONT_FILE_CANDIDATES:
        try:
            if not os.path.isfile(path):
                continue
        except OSError:
            continue
        QFontDatabase.addApplicationFont(path)


def _font_family_covers(family: str, sample: str) -> bool:
    """True when *family* has real glyphs for every char in *sample*."""
    fam = (family or "").strip()
    if not fam or fam.lower() in {
        "monospace", "monospaced", "fixed", "fixedsys",
        "sans serif", "sans-serif", "serif", "cursive", "fantasy",
        "system-ui", "ui-monospace", "ui-sans-serif", "ui-serif",
    }:
        return False
    # Local import: monolith header must also list QRawFont (bundle_viewer.py).
    from PySide6.QtGui import QRawFont as _QRawFont
    rf = _QRawFont.fromFont(QFont(fam))
    if not rf.isValid():
        return False
    gids = rf.glyphIndexesForString(sample)
    return bool(gids) and all(int(g) > 0 for g in gids)


def _cjk_capable_ui_family() -> str | None:
    """Installed family that can render Hangul, or None."""
    _ensure_cjk_application_fonts()
    if QApplication.instance() is None:
        return None
    available = set(QFontDatabase.families())
    for cand in _CJK_FAMILY_PREFERENCE:
        if cand in available and _font_family_covers(cand, _CJK_PROBE):
            return cand
    for name in QFontDatabase.families():
        low = (name or "").strip().lower()
        if low in {
            "monospace", "monospaced", "fixed", "fixedsys",
            "sans serif", "sans-serif", "serif", "cursive", "fantasy",
            "system-ui", "ui-monospace", "ui-sans-serif", "ui-serif",
        }:
            continue
        if _font_family_covers(name, _CJK_PROBE):
            return name
    return None


def _application_ui_font(px: int = UI_FONT_SIZE) -> QFont:
    """The interface font of the system, *px* pixels."""
    # Use the real system UI font — a fresh QApplication defaults to the generic
    # "Sans Serif" alias, which triggers qt.qpa.fonts warnings on macOS/Qt 6.
    _ensure_cjk_application_fonts()
    if sys.platform == "darwin":
        # Named, as the offscreen platform does not know its system font.
        font = QFont(".AppleSystemUIFont")
    else:
        font = QFont(QFontDatabase.systemFont(QFontDatabase.GeneralFont))
    # Linux/WSL Latin faces often lack Hangul; Qt font-merging is unreliable
    # there, so switch the primary face when a CJK font is available. macOS and
    # Windows find the missing letters in their other fonts.
    if (sys.platform not in ("darwin", "win32")
            and not _font_family_covers(font.family(), _CJK_PROBE)):
        cjk = _cjk_capable_ui_family()
        if cjk:
            font = QFont(cjk)
    font.setPixelSize(max(6, int(round(px))))
    return font

# What _set_color_scheme() was last asked for.
_COLOR_SCHEME: dict = {"dark": None}


def _set_color_scheme(dark: Optional[bool]) -> None:
    """Have the desktop draw the title bars dark or light, like the app;
    ``None``: like its other windows. Qt before 6.8 cannot ask for it."""
    app = QApplication.instance()
    hints = app.styleHints() if app is not None else None
    if dark == _COLOR_SCHEME["dark"] or not hasattr(hints, "setColorScheme"):
        return
    _COLOR_SCHEME["dark"] = dark
    hints.setColorScheme({None: Qt.ColorScheme.Unknown, True: Qt.ColorScheme.Dark,
                          False: Qt.ColorScheme.Light}[dark])


def _system_is_dark() -> Optional[bool]:
    """Whether the desktop is dark; ``None`` if it does not say (or Qt before
    6.5, which cannot tell). For going with it: the title bars do from here."""
    _set_color_scheme(None)
    app = QApplication.instance()
    hints = app.styleHints() if app is not None else None
    if hints is None or not hasattr(hints, "colorScheme"):
        return None
    scheme = hints.colorScheme()
    return None if scheme == Qt.ColorScheme.Unknown else scheme == Qt.ColorScheme.Dark


def _ui_font_stylesheet_size(px: int = UI_FONT_SIZE) -> str:
    """CSS font-size token matching _application_ui_font()."""
    return f"{max(6, int(round(px)))}px"


# The interface text size of the settings (px), published by
# AppSettingsViewModel so stylesheet helpers deep in widget code can scale
# without plumbing it through.
_UI_PX_FONT_SIZE: int = UI_FONT_SIZE
# Readability floor for stylesheet text (web parity: --type-micro >= 10px).
UI_TEXT_MIN_PX = 10

# Corner radii, in step with R_SM / R_MD / R_LG / R_WIN of the Rust app
# (theme.rs). Chips and list rows use SM, buttons and fields MD, cards, lists
# and menus LG, windows XL, badges PILL; XS is for thin bars and small marks.
UI_RADIUS_XS = 3
UI_RADIUS_SM = 5
UI_RADIUS_MD = 7
UI_RADIUS_LG = 10
UI_RADIUS_XL = 12
UI_RADIUS_PILL = 999
UI_RADII = (0, UI_RADIUS_XS, UI_RADIUS_SM, UI_RADIUS_MD, UI_RADIUS_LG, UI_RADIUS_XL, UI_RADIUS_PILL)

# Spacing scale, lockstep with web App.vue --sp-* tokens: whole steps on a 4px
# grid (SP_1..SP_6), "H" half-steps midway to the next. 0/1px hairlines and
# layout dimensions above 32px stay literal.
UI_SP_0H = 2
UI_SP_1 = 4
UI_SP_1H = 6
UI_SP_2 = 8
UI_SP_2H = 10
UI_SP_3 = 12
UI_SP_4 = 16
UI_SP_4H = 20
UI_SP_5 = 24
UI_SP_6 = 32
UI_SPACING = (UI_SP_0H, UI_SP_1, UI_SP_1H, UI_SP_2, UI_SP_2H, UI_SP_3, UI_SP_4, UI_SP_4H, UI_SP_5, UI_SP_6)


def _set_ui_px_font_size(px: int) -> None:
    """Record the interface text size for :func:`_ui_px` and the heights."""
    global _UI_PX_FONT_SIZE
    _UI_PX_FONT_SIZE = _clamp_ui_font_px(px or UI_FONT_SIZE)


def _ui_font_px() -> int:
    """The interface text size of the settings."""
    return _UI_PX_FONT_SIZE


def _ui_px(ref_px: float) -> str:
    """Stylesheet ``font-size`` for text designed at *ref_px* at the usual size.

    Scales with Settings › Interface text (web parity: every text size derives
    from ``--ui-font-size``) and never drops below :data:`UI_TEXT_MIN_PX`.
    Widgets pick the new size up when they restyle or are rebuilt.
    """
    scale = _UI_PX_FONT_SIZE / max(UI_FONT_SIZE, 1)
    return f"{max(UI_TEXT_MIN_PX, int(round(ref_px * scale)))}px"


def _ctrl_h(px: float | None = None) -> int:
    """Height of buttons, fields and combo boxes (Rust: ``control_h``)."""
    px = _UI_PX_FONT_SIZE if px is None else px
    return max(26, int(px * 1.25 + 14.5))


def _row_h(px: float | None = None) -> int:
    """Height of the rows of a list or menu (Rust: ``row_h``)."""
    px = _UI_PX_FONT_SIZE if px is None else px
    return max(22, int(px * 1.25 + 10.5))

# ---- Layout ---------------------------------------------------------------
LABEL_WIDTH              = 160  # Width of the frozen task-label column (px).
RULER_HEIGHT             =  40  # Height of the time ruler row (px) - horizontal mode.
RULER_WIDTH              = 120  # Width of the time ruler column (px) - vertical mode.
ROW_HEIGHT               =  22  # Height of each task / core row (px).
ROW_GAP                  =   4  # Vertical gap between rows (px).
STI_ROW_H                =  18  # Height of a collapsed STI row (px)
CPU_LOAD_ROW_H           =  30  # CPU load graph row height (px) - independent of timeline rows.
CPU_LOAD_TITLE_H         =  24  # Height of the CPU load pane's title (px).
CPU_LOAD_ROW_GAP         =   2  # Gap between CPU load rows (px).
CPU_LOAD_COLLAPSED_H     =  20  # Height of a collapsed CPU load row (px - enough to show label).
CPU_LOAD_PANE_MAX_H      = 480  # Max CPU load pane height before inner vertical scroll (web parity).
CPU_LOAD_PCT_COL_PAD     =   6  # Extra padding (px) around measured % text.
STATS_UTIL_BAR_H         =   8  # Core/task CPU % bar height in Statistics panel (px).
STATS_UTIL_ROW_H         =  22  # Row height; matches stats-table row size (px).
STATS_UTIL_ROW_GAP       =   2  # Vertical gap between utilisation rows (px).
STATS_UTIL_LABEL_W       = 150  # Shared label column for core/task util rows (px).
STATS_UTIL_LABEL_MIN_W   =  48  # Minimum util label column (px).
STATS_UTIL_BAR_MIN_W     =  24  # Minimum util progress bar width (px).
STATS_UTIL_PCT_W         =  50  # Fixed CPU % column width (px).
STATS_TABLE_HEADER_H     =  26  # QTableWidget header row height (px).
STATS_TABLE_ROW_H        =  22  # QTableWidget body row height (px).
STATS_TABLE_HSCROLL_H    =  14  # Horizontal scrollbar strip inside wide tables (px).
STATS_MAX_VISIBLE_ROWS   =   8  # Default viewport shows this many rows before v-scroll.
# Core Utilization scroll content includes the Load Balance gauges; default
# viewport shows gauges + this many core bars (more cores scroll).
STATS_CORES_DEFAULT_VISIBLE_ROWS = 6
# The card with the gauges at the usual width of the panel, and the gap below it.
STATS_LB_GAUGE_H         = 158

def _stats_table_viewport_height(visible_rows: int = STATS_MAX_VISIBLE_ROWS,
                                 *, reserve_h_scroll: bool = False) -> int:
    """Pixel height for a stats table showing *visible_rows* body rows."""
    h = STATS_TABLE_HEADER_H + visible_rows * STATS_TABLE_ROW_H + 2
    if reserve_h_scroll:
        h += STATS_TABLE_HSCROLL_H
    return h

STATS_TABLE_DEFAULT_H    = _stats_table_viewport_height()
STATS_TABLE_MIG_DEFAULT_H = _stats_table_viewport_height(reserve_h_scroll=True)

def _stats_util_viewport_height(visible_rows: int = STATS_MAX_VISIBLE_ROWS) -> int:
    """Pixel height for a util-bar list showing *visible_rows* rows."""
    return (visible_rows * STATS_UTIL_ROW_H
            + max(0, visible_rows - 1) * STATS_UTIL_ROW_GAP + 2)

STATS_UTIL_DEFAULT_H     = _stats_util_viewport_height()
# Default Core Utilization viewport: gauges + two core rows (no scroll needed).
STATS_CORES_UTIL_DEFAULT_H = (
    STATS_LB_GAUGE_H + _stats_util_viewport_height(STATS_CORES_DEFAULT_VISIBLE_ROWS))
# Util lists (core/task bars) may shrink to a single row; metric tables keep
# the taller _StatsSectionGrip._MIN_H floor so a header + a few rows remain.
STATS_UTIL_MIN_H         = _stats_util_viewport_height(1)
# Cores share the util min so the grip can shrink below the gauge if needed.
STATS_CORES_UTIL_MIN_H   = STATS_UTIL_MIN_H

# Large-trace load tuning (desktop Statistics / Legend panels).
STATS_LOAD_DEFER_TASKS       = 256   # defer heavy stats sections above this task count
STATS_LOAD_DEFER_CORES       = 32    # defer when core count exceeds this
STATS_LOAD_DEFER_SYNC_ISSUES = 400   # defer when sync-issue rows exceed this
STATS_LOAD_DEFER_SEGMENTS    = 8000  # defer when on-CPU slice count exceeds this
STATS_TABLE_DISPLAY_ROW_CAP  = 2000  # max rows materialised per stats table on load
STATS_HEAVY_SECTIONS         = frozenset({
    "migrations", "exec", "block", "inter", "health",
    "preemption", "priority", "sync", "intervals", "tags",
    "dispatch", "switch_overhead", "concurrency",
    "anomalies", "worst", "crit_path", "patterns",
    "response", "period", "jitter", "preempt_matrix",
    "task_core", "core_time", "wait_owner", "mutex_block",
    "task_health", "switch_reason", "sched_load",
    "activation", "ready_gap", "idle", "sync_level",
})
# Factory default: every Statistics section starts collapsed. SMP-active traces
# expand+pin Core Utilization via ``default_stats_presentation`` (Step 1.1).
STATS_DEFAULT_EXPANDED_SECTIONS = frozenset()

# Investigation categories (Step 1.1). Category is a property of the section —
# reordering must not change it. Keep lockstep with web statsPins.js.
STATS_SECTION_CATEGORIES: Tuple[str, ...] = (
    "OVERVIEW", "TRIAGE", "TIMING", "SCHED", "SYNC", "DETAIL",
)
# Human labels for the investigation-category filter pills (web:
# StatisticsPanel.vue CATEGORY_META). Keep lockstep with that map.
STATS_CATEGORY_LABELS: Dict[str, str] = {
    "OVERVIEW": "Overview",
    "TRIAGE": "Triage",
    "TIMING": "Timing",
    "SCHED": "Scheduling",
    "SYNC": "Sync",
    "DETAIL": "Detail",
}
COMMAND_PALETTE_ACTIONS = (
    ("analysis", "Analysis Findings"),
    ("notebook", "Investigation Notebook"),
    ("statistics", "Statistics"),
    ("find", "Find"),
    ("marks", "Marks"),
    ("ai", "AI Assistant"),
    ("compare", "Trace Compare"),
    ("heatmap", "Migration & Corridor Inspector"),
    ("focus", "Focus Mode"),
    ("settings", "Settings"),
    ("limit-scope", "Limit to C1–Cn"),
    ("fit", "Fit Trace"),
    ("preset-triage", "Statistics preset: Triage"),
    ("preset-latency", "Statistics preset: Latency"),
    ("preset-smp", "Statistics preset: SMP"),
)
# Per-action palette chrome. Keep (id, label) tuples above for compatibility.
# requires: none | trace | two_traces | cursors2
COMMAND_PALETTE_META: Dict[str, Dict[str, Any]] = {
    "analysis": {
        "shortcut": "",
        "synonyms": ("findings", "inbox", "triage"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "notebook": {
        "shortcut": "",
        "synonyms": ("investigation", "bookmarks", "evidence chain", "case notes"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "statistics": {
        "shortcut": "",
        "synonyms": ("stats", "metrics"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "find": {
        "shortcut": "Ctrl+F",
        "synonyms": ("search", "locate"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "marks": {
        "shortcut": "Ctrl+B",
        "synonyms": ("bookmarks", "annotations", "notes", "measurements"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "ai": {
        "shortcut": "",
        "synonyms": ("assistant", "chat", "llm"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "compare": {
        "shortcut": "",
        "synonyms": ("diff", "regression"),
        "requires": "two_traces",
        "disabled": "Open at least two traces",
    },
    "heatmap": {
        "shortcut": "",
        "synonyms": ("migration", "corridor", "heatmap"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "focus": {
        "shortcut": "",
        "synonyms": ("zen", "distraction-free", "fullscreen", "hide panels"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "settings": {
        "shortcut": "Ctrl+,",
        "synonyms": ("preferences", "options", "config"),
        "requires": "none",
        "disabled": "",
    },
    "limit-scope": {
        "shortcut": "",
        "synonyms": ("scope", "c1", "c2"),
        "requires": "cursors2",
        "disabled": "Place at least two cursors (C1–Cn)",
    },
    "fit": {
        "shortcut": "Ctrl+0",
        "synonyms": ("zoom", "reset", "overview", "fit trace"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "preset-triage": {
        "shortcut": "",
        "synonyms": ("workspace", "health"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "preset-latency": {
        "shortcut": "",
        "synonyms": ("workspace", "timing", "response"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
    "preset-smp": {
        "shortcut": "",
        "synonyms": ("workspace", "multicore", "cores"),
        "requires": "trace",
        "disabled": "Open a trace first",
    },
}
COMMAND_PALETTE_RECENT_MAX = 8
# Sections expanded by Ctrl+K workspace presets (others stay collapsed).
# Keep lockstep with web/src/config.js WORKSPACE_PRESETS.
WORKSPACE_PRESETS = {
    # Health overview + full TRIAGE category (incl. Recurring Patterns).
    "preset-triage": (
        "health", "task_health", "anomalies", "worst", "patterns",
    ),
    # Timing / latency path (response, execution, ready, period).
    "preset-latency": (
        "response", "exec", "dispatch", "irq_latency", "block",
        "period", "jitter", "activation", "ready_gap", "crit_path",
    ),
    # Multicore / migration focus.
    "preset-smp": (
        "cores", "migrations", "core_pairs", "affinity", "task_core", "core_time",
    ),
}


def workspace_preset_collapsed(preset_id: str) -> Dict[str, bool]:
    """Statistics collapse map for a workspace preset (expand listed sections)."""
    flags = default_section_collapsed()
    for sid in WORKSPACE_PRESETS.get(str(preset_id) or "", ()):
        if sid in flags:
            flags[sid] = False
    return flags


def _command_palette_norm(text: str) -> str:
    return re.sub(r"[^\w]+", "", str(text or "").lower())


def command_palette_match(
    query: str,
    action_id: str,
    label: str,
    meta: Optional[Dict[str, Any]] = None,
) -> bool:
    """True when *query* matches id, label, or meta synonyms (empty query = all)."""
    q = str(query or "").strip().lower()
    if not q:
        return True
    meta = meta if isinstance(meta, dict) else {}
    parts = [str(action_id or ""), str(label or "")]
    syns = meta.get("synonyms") or ()
    parts.extend(str(s) for s in syns)
    for part in parts:
        if q in part.lower():
            return True
    qn = _command_palette_norm(q)
    if not qn:
        return True
    return any(qn in _command_palette_norm(part) for part in parts)


def _command_palette_match_score(
    query: str,
    action_id: str,
    label: str,
    meta: Optional[Dict[str, Any]] = None,
) -> int:
    """Higher is a better match; 0 means no match (caller filters first)."""
    q = str(query or "").strip().lower()
    if not q:
        return 0
    meta = meta if isinstance(meta, dict) else {}
    aid = str(action_id or "").lower()
    lab = str(label or "").lower()
    syns = [str(s).lower() for s in (meta.get("synonyms") or ())]
    if aid == q or lab == q:
        return 100
    if any(s == q for s in syns):
        return 90
    if aid.startswith(q) or lab.startswith(q):
        return 80
    if any(s.startswith(q) for s in syns):
        return 70
    if q in aid or q in lab:
        return 50
    if any(q in s for s in syns):
        return 40
    qn = _command_palette_norm(q)
    if qn and qn in _command_palette_norm(lab):
        return 30
    return 10


def command_palette_rank(
    actions,
    query: str = "",
    recent_ids=None,
    frequent_counts=None,
    availability_fn: Optional[Callable] = None,
) -> List[Dict[str, Any]]:
    """Rank palette rows: recent/frequent when idle; scored matches when filtering.

    Each row: ``{id, label, shortcut, available, reason}``.
    *availability_fn(aid) -> (bool, reason)*.
    """
    recent = [str(x) for x in (recent_ids or []) if x]
    recent_rank = {aid: i for i, aid in enumerate(recent)}
    freq_map: Dict[str, int] = {}
    for k, v in dict(frequent_counts or {}).items():
        try:
            freq_map[str(k)] = int(v)
        except (TypeError, ValueError):
            continue
    default_order = {
        str(aid): i for i, (aid, _label) in enumerate(actions or ())
    }
    q = str(query or "").strip()
    rows: List[Dict[str, Any]] = []
    for aid, label in actions or ():
        aid_s = str(aid)
        label_s = str(label)
        meta = COMMAND_PALETTE_META.get(aid_s) or {}
        if q and not command_palette_match(q, aid_s, label_s, meta):
            continue
        available = True
        reason = ""
        if availability_fn is not None:
            try:
                ok, why = availability_fn(aid_s)
                available = bool(ok)
                reason = str(why or "")
            except Exception:
                available = True
                reason = ""
        if not available and not reason:
            reason = str(meta.get("disabled") or "Unavailable")
        rows.append({
            "id": aid_s,
            "label": label_s,
            "shortcut": str(meta.get("shortcut") or ""),
            "available": available,
            "reason": reason if not available else "",
            "_score": (
                _command_palette_match_score(q, aid_s, label_s, meta) if q else 0
            ),
        })

    def _sort_key(row: Dict[str, Any]):
        aid = row["id"]
        default_i = default_order.get(aid, 10_000)
        if not q:
            if aid in recent_rank:
                return (0, recent_rank[aid], 0, 0)
            count = freq_map.get(aid, 0)
            if count > 0:
                return (1, -count, default_i, 0)
            return (2, default_i, 0, 0)
        in_recent = 0 if aid in recent_rank else 1
        return (
            -int(row.get("_score") or 0),
            in_recent,
            recent_rank.get(aid, 10_000),
            -freq_map.get(aid, 0),
            default_i,
        )

    rows.sort(key=_sort_key)
    for row in rows:
        row.pop("_score", None)
    return rows

def _trace_segment_count(trace: "BtfTrace") -> int:
    segs = getattr(trace, "segments", None)
    if segs is not None:
        return len(segs)
    store = getattr(trace, "segStore", None) or getattr(trace, "seg_store", None)
    count = getattr(store, "count", None)
    if count is not None:
        return int(count)
    return 0

def trace_needs_deferred_stats_load(trace: "BtfTrace") -> bool:
    """True when statistics sections should populate after the first paint."""
    return (
        len(trace.tasks) > STATS_LOAD_DEFER_TASKS
        or len(getattr(trace, "core_names", None) or []) > STATS_LOAD_DEFER_CORES
        or len(getattr(trace, "sync_issues", None) or []) > STATS_LOAD_DEFER_SYNC_ISSUES
        or _trace_segment_count(trace) > STATS_LOAD_DEFER_SEGMENTS
    )

def cap_stats_table_rows(rows: list, cap: int = STATS_TABLE_DISPLAY_ROW_CAP) -> tuple:
    """Return (rows[:cap], footnote_or_none) for oversized on-screen tables."""
    n = len(rows)
    if n <= cap:
        return rows, None
    return rows[:cap], (
        f"Showing first {cap:,} of {n:,} rows — use Export for the full list."
    )

def default_section_collapsed() -> Dict[str, bool]:
    """Factory collapsed flags for statistics panel sections (shared with MVVM).

    All sections start collapsed. SMP-active traces expand+pin Core Utilization
    via ``default_stats_presentation``. Keep keys in lockstep with web
    ``SECTION_COLLAPSE_REFS`` / ``STATS_PINNABLE_SECTIONS``.
    """
    return {sid: True for sid in STATS_PINNABLE_SECTIONS}


# Per-core util above this counts as meaningful activity for SMP-active
# presentation (Step 1.1). Declared core count alone is not enough.
STATS_SMP_ACTIVE_MIN_UTIL_PCT = 0.01


def stats_trace_is_smp_active(trace, *, min_util_pct: float = STATS_SMP_ACTIVE_MIN_UTIL_PCT) -> bool:
    """True when meaningful non-IDLE/TICK work is observed on more than one core.

    Uses cached ``trace.core_util_pct`` when present (full-trace util). This
    drives initial Statistics presentation only — not topology or feature gates.
    """
    if trace is None:
        return False
    names = list(getattr(trace, "core_names", None) or [])
    pct_map = getattr(trace, "core_util_pct", None) or {}
    if not names and pct_map:
        names = list(pct_map.keys())
    active = 0
    threshold = float(min_util_pct)
    for core in names:
        try:
            pct = float(pct_map.get(core, 0.0))
        except (TypeError, ValueError):
            pct = 0.0
        if pct > threshold:
            active += 1
            if active > 1:
                return True
    return False


def default_stats_presentation(trace=None) -> Tuple[List[str], Dict[str, bool]]:
    """Initial pins + collapsed map for a newly opened trace (or Reset to Defaults).

    SMP-active → pin+expand ``cores`` only. Otherwise all collapsed, none pinned.
    """
    collapsed = default_section_collapsed()
    pins: List[str] = []
    if stats_trace_is_smp_active(trace):
        pins = ["cores"]
        collapsed["cores"] = False
    return pins, collapsed


def stats_section_category(section_id: str) -> Optional[str]:
    """Return the category badge for *section_id*, or None if unknown."""
    return STATS_SECTION_CATEGORY.get(str(section_id or "").strip())


def sanitize_section_collapsed(src) -> Optional[Dict[str, bool]]:
    """Portable-session collapse map (web ``sanitizeSectionCollapsed``)."""
    if not isinstance(src, dict):
        return None
    allowed = set(default_section_collapsed())
    out: Dict[str, bool] = {}
    for key, val in src.items():
        sid = str(key or "").strip()
        if sid not in allowed or not isinstance(val, bool):
            continue
        out[sid] = val
    return out or None


def merge_section_collapsed(src) -> Dict[str, bool]:
    """Fill missing section IDs from ``default_section_collapsed()``."""
    out = default_section_collapsed()
    extra = sanitize_section_collapsed(src)
    if extra:
        out.update(extra)
    return out


def section_collapsed_to_rc(flags) -> str:
    """Serialize collapse map for btf_viewer.rc ``[stats] section_collapsed``."""
    merged = merge_section_collapsed(flags if isinstance(flags, dict) else None)
    return ",".join(
        f"{sid}:{'1' if merged[sid] else '0'}"
        for sid in default_section_collapsed()
    )


def section_collapsed_from_rc(raw) -> Dict[str, bool]:
    """Restore collapse map from rc / portable JSON."""
    if raw is None:
        return default_section_collapsed()
    if isinstance(raw, dict):
        return merge_section_collapsed(raw)
    text = str(raw).strip()
    if not text:
        return default_section_collapsed()
    parsed: Dict[str, bool] = {}
    allowed = set(default_section_collapsed())
    for part in text.replace(";", ",").split(","):
        token = part.strip()
        if not token:
            continue
        if ":" in token:
            sid, val = token.split(":", 1)
            sid = sid.strip()
            if sid in allowed:
                parsed[sid] = val.strip().lower() in ("1", "true", "yes")
        elif token in allowed:
            parsed[token] = True
    return merge_section_collapsed(parsed)

# Statistics sections that can be pinned open (stay expanded) and the default
# display order. Keep in sync with web/src/utils/statsPins.js.
# OVERVIEW → TRIAGE → TIMING → SCHED → SYNC → DETAIL (Step 1.1).
# Category badges stay with the section after user reordering.
STATS_PINNABLE_SECTIONS: Tuple[str, ...] = (
    # OVERVIEW — is the system generally healthy?
    "cores",
    "health",
    "task_health",
    # TRIAGE — what deserves attention?
    "anomalies",
    "worst",
    "patterns",
    # TIMING — what timing behavior explains it?
    "response",
    "exec",
    "dispatch",
    "irq_latency",
    "block",
    "crit_path",
    "period",
    "jitter",
    "inter",
    "activation",
    "ready_gap",
    # SCHED — scheduling / CPU / SMP
    "task_core",
    "core_time",
    "migrations",
    "core_pairs",
    "affinity",
    "preempt_matrix",
    "preemption",
    "priority",
    "concurrency",
    "switch_reason",
    "sched_load",
    # SYNC — blocking and synchronization
    "mutex_block",
    "wait_owner",
    "sync",
    "queue",
    "sync_level",
    # DETAIL — supporting / lower-level measurements
    "core_breakdown",
    "idle",
    "switch_overhead",
    "tasks",
    "distrib",
    "intervals",
    "tags",
    "lifecycle",
    "deadline",
)

# Section id → StatisticsPanel header title (no scope suffix).
# Keep lockstep with web/src/utils/statsPins.js STATS_SECTION_TITLES.
STATS_SECTION_TITLES: Dict[str, str] = {
    "cores": "Core Utilization (excl. IDLE/TICK)",
    "health": "Trace Health (TICK)",
    "task_health": "Task Health",
    "anomalies": "Timeline Anomalies",
    "worst": "Worst Events",
    "patterns": "Recurring Patterns",
    "response": "Response Time",
    "exec": "Execution Time Per Slice",
    "dispatch": "Dispatch / Scheduling Latency",
    "irq_latency": "Interrupt Latency",
    "block": "Off-CPU Gap",
    "crit_path": "Critical Path",
    "period": "Period / Jitter",
    "jitter": "Unified Jitter",
    "inter": "Inter-Arrival Time",
    "activation": "Fitted Periodic Deviation",
    "ready_gap": "Ready-Gap (Starvation)",
    "task_core": "Task × Core",
    "core_time": "Core Utilization Over Time",
    "migrations": "Core Migrations",
    "core_pairs": "Core-Pair Migration Summary",
    "affinity": "Core Affinity",
    "preempt_matrix": "Preemption Matrix",
    "preemption": "Preemption Chain Analysis",
    "priority": "Priority Inheritance",
    "concurrency": "Concurrent Core Active Distribution",
    "switch_reason": "Switch Reason Breakdown",
    "sched_load": "Scheduling Load Over Time",
    "mutex_block": "Mutex Blocking",
    "wait_owner": "Waiter × Owner",
    "sync": "Mutex / Semaphore",
    "queue": "Queue",
    "sync_level": "Queue Backlog / Semaphore Level",
    "core_breakdown": "Core Time Breakdown",
    "idle": "Idle Analysis",
    "switch_overhead": "Kernel Switch Overhead",
    "tasks": "Top Tasks by CPU (excl. IDLE/TICK)",
    "distrib": "Distribution Explorer",
    "intervals": "Interval Analysis",
    "tags": "Tag Analysis",
    "lifecycle": "Task Lifecycle",
    "deadline": "Deadlines / CPU budget",
}


def stats_section_title(section_id: str) -> str:
    sid = str(section_id or "").strip()
    return STATS_SECTION_TITLES.get(sid) or sid


def find_stats_sections(query: str) -> List[Tuple[str, str]]:
    """Return ``(id, title)`` pairs whose title/id contains *query*.

    A match against an investigation-category label (e.g. "Triage") is
    returned as a synthetic ``cat:<CATEGORY>`` id ahead of individual
    section hits, so a caller can expand every section in that category
    instead of jumping to a single one. Keep lockstep with web
    statsPins.js ``findStatsSections``.
    """
    q = str(query or "").strip().lower()
    if not q:
        return []
    out: List[Tuple[str, str]] = []
    for cat in STATS_SECTION_CATEGORIES:
        label = STATS_CATEGORY_LABELS.get(cat, cat)
        if q in label.lower():
            count = sum(
                1 for sid in STATS_PINNABLE_SECTIONS
                if STATS_SECTION_CATEGORY.get(sid) == cat
            )
            if count:
                out.append((f"cat:{cat}", f"{label} (all {count})"))
    for sid in STATS_PINNABLE_SECTIONS:
        title = stats_section_title(sid)
        if q in title.lower() or q in sid.lower():
            out.append((sid, title))
    return out


# Href / palette prefixes an AI or a link may wrap a section reference in.
_STATS_SECTION_REF_PREFIXES: Tuple[str, ...] = (
    "btfstats:section/", "btfstats:", "stats-section:", "stats:section/",
    "section/", "stats/", "cat:",
)


def resolve_stats_section_id(raw: str) -> str:
    """Map an AI / link string to a canonical Statistics section id, or ``""``.

    Accepts an exact id, a header title (``Ready-Gap (Starvation)``), a
    ``btfstats:section/<id>`` / ``stats-section:<id>`` href, or a loose spelling
    (``ready-gap``, ``ready gap``). Keep lockstep with
    ``web/src/utils/statsPins.js`` ``resolveStatsSectionId``.
    """
    s = str(raw or "").strip()
    if not s:
        return ""
    low = s.lower()
    for pre in _STATS_SECTION_REF_PREFIXES:
        if low.startswith(pre):
            s = s[len(pre):].strip().strip("/")
            low = s.lower()
            break
    if s in STATS_PINNABLE_SECTIONS:
        return s
    if low in STATS_PINNABLE_SECTIONS:
        return low
    snake = re.sub(r"[^a-z0-9]+", "_", low).strip("_")
    if snake in STATS_PINNABLE_SECTIONS:
        return snake
    for sid, title in STATS_SECTION_TITLES.items():
        if title.lower() == low:
            return sid
    for sid, _title in find_stats_sections(s):
        if not sid.startswith("cat:"):
            return sid
    return ""


def command_palette_stats_section_actions() -> List[Tuple[str, str]]:
    """Synthetic palette rows: ``stats-section:<id>`` → ``Stats: <title>``."""
    return [
        (f"stats-section:{sid}", f"Stats: {stats_section_title(sid)}")
        for sid in STATS_PINNABLE_SECTIONS
    ]

# Section id → category label (exactly one primary category each).
STATS_SECTION_CATEGORY: Dict[str, str] = {
    "cores": "OVERVIEW",
    "health": "OVERVIEW",
    "task_health": "OVERVIEW",
    "anomalies": "TRIAGE",
    "worst": "TRIAGE",
    "patterns": "TRIAGE",
    "response": "TIMING",
    "exec": "TIMING",
    "dispatch": "TIMING",
    "irq_latency": "TIMING",
    "block": "TIMING",
    "crit_path": "TIMING",
    "period": "TIMING",
    "jitter": "TIMING",
    "inter": "TIMING",
    "activation": "TIMING",
    "ready_gap": "TIMING",
    "task_core": "SCHED",
    "core_time": "SCHED",
    "migrations": "SCHED",
    "core_pairs": "SCHED",
    "affinity": "SCHED",
    "preempt_matrix": "SCHED",
    "preemption": "SCHED",
    "priority": "SCHED",
    "concurrency": "SCHED",
    "switch_reason": "SCHED",
    "sched_load": "SCHED",
    "mutex_block": "SYNC",
    "wait_owner": "SYNC",
    "sync": "SYNC",
    "queue": "SYNC",
    "sync_level": "SYNC",
    "core_breakdown": "DETAIL",
    "idle": "DETAIL",
    "switch_overhead": "DETAIL",
    "tasks": "DETAIL",
    "distrib": "DETAIL",
    "intervals": "DETAIL",
    "tags": "DETAIL",
    "lifecycle": "DETAIL",
    "deadline": "DETAIL",
}

# Backward-compatible alias: TRIAGE category members.
STATS_TRIAGE_SECTIONS: Tuple[str, ...] = tuple(
    sid for sid, cat in STATS_SECTION_CATEGORY.items() if cat == "TRIAGE"
)

# Low-saturation category badge colours (Step 1.1-color). Values are
# (background, foreground, border). Text remains the primary identifier;
# colour is a secondary cue only. Keep lockstep with web CSS variables /
# statsPins.js STATS_CATEGORY_BADGE_COLORS.
STATS_CATEGORY_BADGE_COLORS: Dict[str, Dict[str, Tuple[str, str, str]]] = {
    "OVERVIEW": {
        "light": ("#E8EDF2", "#536475", "#B8C4CF"),
        "dark":  ("#26313B", "#C3CED8", "#4A5966"),
    },
    "TRIAGE": {
        "light": ("#F7EDD7", "#8A641F", "#DFC68E"),
        "dark":  ("#3A3020", "#E2C27C", "#675630"),
    },
    "TIMING": {
        "light": ("#E3EDF9", "#426A9E", "#AFC7E5"),
        "dark":  ("#243449", "#A9C5E8", "#47658A"),
    },
    "SCHED": {
        "light": ("#ECE8F7", "#665A98", "#C5BCE0"),
        "dark":  ("#302C44", "#C1B7E3", "#5D557B"),
    },
    "SYNC": {
        "light": ("#E2F1EF", "#39746F", "#ADD2CD"),
        "dark":  ("#203A38", "#9DD0CA", "#426C68"),
    },
    "DETAIL": {
        "light": ("#ECEDEF", "#656B72", "#C8CBD0"),
        "dark":  ("#303337", "#C0C4C9", "#565B61"),
    },
}


def stats_category_badge_colors(
    category: str, *, dark: bool = True,
) -> Tuple[str, str, str]:
    """Return (bg, fg, border) for a Statistics category badge."""
    key = "dark" if dark else "light"
    palette = STATS_CATEGORY_BADGE_COLORS.get(str(category or "").strip().upper())
    if not palette:
        return STATS_CATEGORY_BADGE_COLORS["DETAIL"][key]
    return palette[key]


# Statistics section-header pin (Desktop/Web lockstep): narrow vertical bar.
STATS_PIN_SLOT_W = 14
STATS_PIN_SLOT_H = 22
STATS_PIN_ICON_PX = 14

_STATS_HEADER_CHIP_FRAME = (
    f" border:none; border-radius:{UI_RADIUS_SM}px; padding:3px 6px; font-weight:700;"
)


def stats_category_badge_stylesheet(category: str, *, dark: bool = True) -> str:
    """Qt stylesheet for a tinted category badge (secondary to the section title)."""
    bg, fg, _border = stats_category_badge_colors(category, dark=dark)
    return (
        f"color:{fg}; background-color:{bg};{_STATS_HEADER_CHIP_FRAME}"
        f" font-size:{max(9, round(_ui_font_px() * 0.76))}px; letter-spacing:0.3px;"
    )


def stats_meta_chip_colors(kind: str, *, dark: bool = True) -> Tuple[str, str, str]:
    """Return (fg, bg, border) for Scope / Filtered header chips.

    Uses solid hex colours (not CSS ``rgba(..., 0.x)``) so Qt Style Sheets
    parse reliably under the app-wide ``QLabel`` theme.
    """
    k = str(kind or "").strip().lower()
    if k in ("scope", "scoped"):
        if dark:
            return ("#9EC5E8", "#283A47", "#3A6A8A")
        return ("#1A5276", "#D6EAF8", "#85C1E9")
    # Filtered (and unknown kinds)
    if dark:
        return ("#E0C070", "#3A3420", "#8A7040")
    return ("#7D6608", "#F9E79F", "#D4AC0D")


def stats_meta_chip_stylesheet(kind: str, *, dark: bool = True) -> str:
    """Qt stylesheet for Scope / Filtered section-header chips (Web parity)."""
    fg, bg, _border = stats_meta_chip_colors(kind, dark=dark)
    return (
        f"color:{fg}; background-color:{bg};{_STATS_HEADER_CHIP_FRAME}"
        f" font-size:{max(9, round(_ui_font_px() * 0.76))}px;"
    )


# Analysis Finding id -> Statistics section id (Step-1 item 7: non-AI
# "Investigate" routes straight to the relevant Statistics section instead of
# requiring the AI Assistant). Keep in sync with
# web/src/utils/workflowAnalysis.js FINDING_SECTION_MAP.
FINDING_SECTION_MAP: dict = {
    "load_imbalance": "cores",
    "load_balance_ok": "cores",
    "load_balance_moderate": "cores",
    "top_cpu": "tasks",
    "exec_max": "exec",
    "blocking": "block",
    "priority_inversion": "priority",
    "thrashing": "migrations",
    "hot_pairs": "core_pairs",
    "deadlines": "deadline",
    "tick_health": "health",
    "missed_ticks": "health",
    "sync_bounce": "sync",
    "sync_issues": "sync",
    "migration_burst_anomaly": "migrations",
    "wcet_anomaly": "exec",
    "irq_latency": "irq_latency",
}

# One-line (or short paragraph) help shown under every Statistics section
# title. Keep lockstep with web ``config.js`` ``STATS_SECTION_HELP``.
STATS_SECTION_HELP: dict[str, str] = {
    "cores": (
        "Per-core busy percent excluding IDLE and TICK. The gauge scores "
        "load balance across cores. Drag the grip to show more cores."
    ),
    "health": (
        "TICK interval regularity, missed-tick estimate, and large gaps. "
        "Click a gap to jump. Tickless traces are expected to have uneven intervals."
    ),
    "core_breakdown": (
        "How each core's scoped span splits into active task time, IDLE, TICK, "
        "and leftover gap. Click a core to show it in Core View."
    ),
    "concurrency": (
        "How much of the scoped span had 0, 1, 2, … cores running a user task "
        "at once. Click a row to open the concurrency plot."
    ),
    "switch_reason": (
        "Why each task went off-CPU: preempted (another task ran on its core), "
        "blocked (sync take/recv), suspended, or waiting for its next period. "
        "Heuristic from slice overlap and STI events."
    ),
    "sched_load": (
        "Context-switch rate and load-balance spread (util σ, score) per equal "
        "time bin, so an imbalance or a switching burst can be placed in time. "
        "Click a bin to jump the timeline there."
    ),
    "activation": (
        "How far each task activation lands from a fitted ideal periodic clock "
        "(phi + k·T, T = p50 inter-arrival). Large values are release jitter "
        "against the schedule, not just against the previous release. Click a "
        "row to open the activation-latency distribution chart."
    ),
    "ready_gap": (
        "Per task, off-CPU time it spent arguably able to run: gaps where "
        "another task ran (preempted), it waited on a lock (blocked), or the "
        "cause is unknown. Sleeping and period-waiting are excluded. Longest "
        "and total rank starvation. Click a row to open the ready-gap "
        "distribution chart."
    ),
    "idle": (
        "Per core: total IDLE time, the longest single idle stretch, how many "
        "idle fragments, and p95. The note gives the longest window where every "
        "core was idle at once — headroom, or a stall if work was pending. "
        "Click a core to open the idle-fragment distribution chart."
    ),
    "sync_level": (
        "Running fill level of every queue and semaphore (+1 on give/send, -1 "
        "on take/recv). Peak level, time spent at the peak, level at end of "
        "scope, and starved take/recv attempts on an empty object. Click a row "
        "to jump to peak onset (or the first starve if there is no peak)."
    ),
    "switch_overhead": (
        "Time from one task leaving a core to the next task running (kernel "
        "switch gap). Click a core to open the switch-overhead plot."
    ),
    "tasks": (
        "Top user tasks by CPU share of the scoped span, excluding IDLE and TICK. "
        "Click a name to highlight that task on the timeline."
    ),
    "migrations": (
        "Tasks that ran on more than one core: count, rate, dwell, ping-pong, "
        "and STI proximity. Click a row to open the migration plot."
    ),
    "core_pairs": (
        "Directed core-to-core migration counts, bounce-backs, and average gap. "
        "Click a pair to open the pair plot."
    ),
    "affinity": (
        "Last affinity mask vs cores actually used. Violations are runs outside "
        "the mask. Click a task to highlight it."
    ),
    "task_core": (
        "Share of the scoped span each task spent on each core. Click a cell "
        "to jump to the first slice on that core."
    ),
    "core_time": (
        "Per-core busy percent in equal time bins of the current scope. "
        "Click a bin to zoom that window."
    ),
    "lifecycle": (
        "Create, delete, suspend, and resume STI events, plus alive span and "
        "run count. Click a task to jump to create (when present) and highlight it."
    ),
    "deadline": (
        "Slice duration vs per-task deadline, and CPU% vs budget. Configure "
        "thresholds in Settings → Display. Click a row to jump to that slice."
    ),
    "task_health": (
        "Heuristic score from measured statistics, not an AI probability. "
        "Click a band to open that Statistics section."
    ),
    "anomalies": (
        "Unusual long tails, migration / preemption / ISR / wakeup bursts, "
        "CPU spikes, idle gaps, response-time tails, mutex-wait spikes, "
        "and deadline misses in the current scope. Click a row to zoom, "
        "place C1–C2, and open the matching table. Investigate… sends the "
        "selected (or top) anomaly to the AI tab."
    ),
    "worst": (
        "Longest execution, blocking, inter-arrival, and heuristic response "
        "episodes. Click a row to jump and set cursors on that episode."
    ),
    "crit_path": (
        "Longest heuristic ready→completion windows. Exec is own on-CPU time; "
        "Off-CPU is Duration − Exec. Preempt, Wait, and Migration overlap and "
        "are not a stacked split of Duration. Click a component to jump to "
        "that episode. Not a kernel release/completion pair."
    ),
    "patterns": (
        "Anomaly kinds that repeat for the same task in this scope. Click a "
        "row to jump to the worst instance."
    ),
    "exec": (
        "On-CPU slice duration per task: runs, CPU%, min/avg/max, jitter "
        "(max−min), σ, p95, and p99. Click the task for the plot; click min, "
        "max, p95, or p99 to jump to that slice."
    ),
    "block": (
        "Off-CPU gap from one slice end to the next activation. Click the "
        "task for the plot; click min, max, p95, or p99 to jump to that gap."
    ),
    "response": (
        "Heuristic ready→completion from the previous slice end to this slice "
        "end (first slice = exec duration). Not an explicit BTF "
        "release/completion pair. Click the task to open the Response plot; "
        "click Min / Max / p50 / p90 / p95 / p99 / p99.9 to jump to that event."
    ),
    "dispatch": (
        "Ready time from STI resume / create; dispatch = next switch-in. "
        "Sync-object wakes are not attributed (no woken-task id in BTF)."
    ),
    "irq_latency": (
        "Timer deadline-to-handler latency from interrupt_latency STI samples, "
        "grouped by servicing core and IRQ. Duration comes from the note ticks "
        "and Hz, not from the later trace-write marker. Click a row to open "
        "the histogram; click a plot point to jump to that sample marker."
    ),
    "inter": (
        "Time between successive activations of the same task. Click the "
        "task for the plot; click min, max, p95, or p99 to jump to that gap."
    ),
    "period": (
        "Expected period is the median inter-arrival. Missed = gap > 1.5× "
        "expected; extra = gap < 0.5× expected; burst = gap < 0.25× expected. "
        "Spark is inter-arrival over time. Click a time to jump; click the "
        "task to open the Inter-arrival plot."
    ),
    "jitter": (
        "Max−min spread and CV for execution, blocking, inter-arrival, "
        "heuristic response, STI dispatch latency, and wake-to-run "
        "(response wait stand-in). Click a column to open the matching plot."
    ),
    "distrib": (
        "Pick a metric and task, then open the existing histogram/CDF plot. "
        "Wake is heuristic response wait; dispatch uses STI resume/create → switch-in."
    ),
    "preemption": (
        "Victim × preemptor pairs while the victim is off-CPU on the same core. "
        "Click a row to open the preemption plot for that pair."
    ),
    "preempt_matrix": (
        "Victim × preemptor overlap during off-CPU gaps on the same core. "
        "Click a ranking row or matrix cell to jump to the longest overlap."
    ),
    "priority": (
        "Tasks boosted above their create priority by set_priority STI events. "
        "Orange bands = boost; red = classic L/M/H pattern (medium-priority "
        "task between base and peak)."
    ),
    "sync": (
        "Pairs take/give STI events by object pointer (0x........). Flags "
        "orphan gives, unmatched takes, delete-while-held, and multi-mutex "
        "hold at trace end (deadlock risk). Click an object to open the "
        "hold-duration distribution chart."
    ),
    "wait_owner": (
        "Heuristic mutex handoff matrix: the next distinct acquirer is treated "
        "as the waiter for the previous hold. Not a kernel wait queue. Click a "
        "cell to zoom the longest handoff."
    ),
    "mutex_block": (
        "Per-task mutex wait totals from heuristic handoffs (next distinct "
        "acquirer × previous holder). Not a kernel wait queue. Click a row to "
        "open the mutex-wait distribution chart."
    ),
    "queue": (
        "Pairs send/recv STI events by queue pointer (0x........). Click an "
        "object to open the hold-duration distribution chart."
    ),
    "intervals": (
        "Paired interval_start / interval_stop STI events. Click a row to "
        "open the interval plot."
    ),
    "tags": (
        "tag0_event … tag7_event STI sample values. Click a row to open "
        "the tag plot."
    ),
}


def normalize_stats_pins(raw) -> List[str]:
    """Return a de-duplicated, ordered list of valid pinned section IDs."""
    allowed = set(STATS_PINNABLE_SECTIONS)
    out: List[str] = []
    seen: set = set()
    if raw is None:
        return out
    if isinstance(raw, str):
        items = [p.strip() for p in raw.replace(";", ",").split(",")]
    elif isinstance(raw, (list, tuple)):
        items = list(raw)
    else:
        return out
    for item in items:
        sid = str(item or "").strip()
        if not sid or sid in seen or sid not in allowed:
            continue
        seen.add(sid)
        out.append(sid)
    return out

def stats_pins_to_rc(pins: List[str]) -> str:
    """Serialize pin list for btf_viewer.rc ``[stats] pinned_sections``."""
    return ",".join(normalize_stats_pins(pins))

# Saved with the section order, as ``[stats] section_order_version``.
STATS_SECTION_ORDER_VERSION = "2"

def stats_section_order_from_rc(raw, version="") -> List[str]:
    """The section order of the settings file.

    Heals an order without the current *version* that is just the catalogue with
    a few sections tacked on at the end — what older builds wrote whenever the
    catalogue gained a section (the new IDs were appended after every existing
    one instead of dropped into their own group). A section dragged to the end
    looks the same, so an order saved since then is left untouched.
    """
    preferred = normalize_stats_pins(raw)
    catalogue = list(STATS_PINNABLE_SECTIONS)
    if (str(version or "").strip() != STATS_SECTION_ORDER_VERSION
            and set(preferred) == set(catalogue)):
        cat_index = {sid: i for i, sid in enumerate(catalogue)}
        # All but the last five in catalogue order: sorting gives the catalogue.
        head = preferred[:-5]
        if head == sorted(head, key=cat_index.__getitem__):
            return catalogue
    return normalize_stats_section_order(preferred)

def normalize_stats_section_order(raw) -> List[str]:
    """Full statistics section order: preferred IDs first, then catalogue defaults."""
    preferred = normalize_stats_pins(raw)
    catalogue = list(STATS_PINNABLE_SECTIONS)
    if not preferred:
        return catalogue
    cat_index = {sid: i for i, sid in enumerate(catalogue)}
    seen = set(preferred)
    out = list(preferred)
    # A catalogue-ordered saved list that simply predates a newer section: drop
    # the new IDs into their own group rather than after every existing one.
    splice = out == sorted(out, key=cat_index.__getitem__)
    for sid in catalogue:
        if sid in seen:
            continue
        if splice:
            pos = next((j for j, h in enumerate(out)
                        if cat_index[h] > cat_index[sid]), len(out))
            out.insert(pos, sid)
        else:
            out.append(sid)
    return out

def stats_section_order_to_rc(order: List[str]) -> str:
    """Serialize section order for btf_viewer.rc ``[stats] section_order``."""
    return ",".join(normalize_stats_section_order(order))

def move_stats_section(order, src: str, dst: str) -> List[str]:
    """Move ``src`` to the place of ``dst``: before it when it comes from below,
    after it when it comes from above."""
    cur = normalize_stats_section_order(order)
    src_s = str(src or "").strip()
    dst_s = str(dst or "").strip()
    if (not src_s or not dst_s or src_s == dst_s
            or src_s not in cur or dst_s not in cur):
        return cur
    at = cur.index(dst_s)
    cur.remove(src_s)
    cur.insert(at, src_s)
    return cur

def default_stats_section_order() -> List[str]:
    """Built-in statistics section order (catalogue order)."""
    return list(STATS_PINNABLE_SECTIONS)

def is_default_stats_section_order(order) -> bool:
    """True when ``order`` matches the built-in catalogue sequence."""
    return normalize_stats_section_order(order) == default_stats_section_order()

def default_section_table_heights() -> Dict[str, int]:
    """Default max heights for collapsible statistics tables (shared with MVVM)."""
    return {
        "cores": STATS_CORES_UTIL_DEFAULT_H,
        "tasks": STATS_UTIL_DEFAULT_H,
        "migrations": STATS_TABLE_MIG_DEFAULT_H,
        "anomalies": STATS_TABLE_DEFAULT_H,
        "worst": STATS_TABLE_DEFAULT_H,
        "period": STATS_TABLE_DEFAULT_H,
        "task_core": STATS_TABLE_DEFAULT_H,
        "wait_owner": STATS_TABLE_DEFAULT_H,
        "task_health": STATS_TABLE_DEFAULT_H,
        "response": STATS_TABLE_DEFAULT_H,
        "crit_path": STATS_TABLE_DEFAULT_H,
        "preempt_matrix": STATS_TABLE_DEFAULT_H,
        "mutex_block": STATS_TABLE_DEFAULT_H,
        "core_time": STATS_TABLE_DEFAULT_H,
        "jitter": STATS_TABLE_DEFAULT_H,
        "distrib": STATS_TABLE_DEFAULT_H,
        "patterns": STATS_TABLE_DEFAULT_H,
        "exec": STATS_TABLE_DEFAULT_H,
        "block": STATS_TABLE_DEFAULT_H,
        "inter": STATS_TABLE_DEFAULT_H,
        "activation": STATS_TABLE_DEFAULT_H,
        "ready_gap": STATS_TABLE_DEFAULT_H,
        "idle": STATS_TABLE_DEFAULT_H,
        "sync_level": STATS_TABLE_DEFAULT_H,
        "preemption": STATS_TABLE_MIG_DEFAULT_H,
        "priority": STATS_TABLE_DEFAULT_H,
        "intervals": STATS_TABLE_DEFAULT_H,
        "lifecycle": STATS_TABLE_DEFAULT_H,
        "core_pairs": STATS_TABLE_DEFAULT_H,
        "core_breakdown": STATS_TABLE_DEFAULT_H,
        "affinity": STATS_TABLE_DEFAULT_H,
        "sync": STATS_TABLE_DEFAULT_H,
        "queue": STATS_TABLE_DEFAULT_H,
        "sync_issues": STATS_TABLE_MIG_DEFAULT_H,
        "health": STATS_TABLE_DEFAULT_H,
        "dispatch": STATS_TABLE_DEFAULT_H,
        "irq_latency": STATS_TABLE_DEFAULT_H,
        "switch_overhead": STATS_TABLE_DEFAULT_H,
        "concurrency": STATS_TABLE_DEFAULT_H,
        "switch_reason": STATS_TABLE_DEFAULT_H,
        "sched_load": STATS_TABLE_DEFAULT_H,
    }

STI_WAVEFORM_H           =  80  # Height of an expanded STI waveform row (px).
STI_LINE_STYLE           = "linear"  # Default STI waveform draw style: "step" or "linear".

# First-run window geometry defaults (used when btf_viewer.rc is absent).
DEFAULT_WINDOW_WIDTH     = 1916
DEFAULT_WINDOW_HEIGHT    = 1088
DEFAULT_WINDOW_X         = 254
DEFAULT_WINDOW_Y         = 47
DEFAULT_DOCK_LAYOUT_VERSION = "12"

# Right-panel tab indices (Statistics / Marks / Find / Legend / AI — web parity).
_PANEL_TAB_STATS = 0
_PANEL_TAB_MARKS = 1
_PANEL_TAB_FIND  = 2
_PANEL_TAB_LEGEND = 3
_PANEL_TAB_AI    = 4
# Keep empty so first run uses code-driven dock sizing/tab defaults instead
# of a host-dependent serialized Qt dock_state blob.
DEFAULT_DOCK_STATE_B64 = ""

# Regex pattern: only tag_event and tag0_event...tag7_event channels can be expanded.
# Uses a capturing group so the digit (if any) can be extracted for sort ordering.
_STI_EXPANDABLE_RE = re.compile(r'^tag([0-7])?_event$', re.IGNORECASE)

def _is_tag_sti_channel(channel: str) -> bool:
    """Return True if *channel* is a tag_event / tag[0-7]_event channel (expandable)."""
    return bool(_STI_EXPANDABLE_RE.match(channel))

def _sti_channel_sort_key(channel: str) -> tuple:
    """Sort key placing tag channels first, then everything else alphabetically.

    Order:
      1. tag_event          (treated as digit -1 so it precedes tag0)
      2. tag0_event ... tag7_event  (numeric digit order)
      3. all other channels (alphabetical)
    """
    m = _STI_EXPANDABLE_RE.match(channel)
    if m:
        digit = m.group(1)
        return (0, int(digit) if digit else -1, channel.lower())
    return (1, 0, channel.lower())
STI_MARKER_H             =   3  # Height of an STI marker triangle (px).
MIN_SEG_WIDTH            = 1.0  # Minimum painted width of a task segment (px).
LABEL_BOTTOM_MARGIN      =  10  # Gap (px) between bottom edge of a vertical label and the timeline.

# ---- Performance / Level-of-Detail ----------------------------------------
_TIMESCALE_PER_PX_DEFAULT= 2.0    # Initial zoom level (nanoseconds per screen pixel).
# Qt QScrollBar range is capped near INT_MAX; keep scene timeline width below this.
_MAX_SCENE_TIMELINE_PX   = 2_000_000_000
# Virtual time-axis scrollbar maps the full trace into this range when zoomed in.
_VIRT_SCROLL_MAX         = 2_000_000_000
_HOVER_HIGHLIGHT_ENABLED = False  # Highlight task bars when hovering the label (default off).
_DEFAULT_TIME_DECIMALS  = 3       # Decimal digits shown in UI time displays (tooltips, cursors, etc.) (0-9).
# _BatchRowItem.paint() LOD thresholds (Qt levelOfDetail: 1.0 = 100% zoom).
_PAINT_LOD_COARSE        = 0.45   # Below: merge nearby segments, skip pen outlines.
_PAINT_LOD_MICRO         = 0.12   # Below: draw one tinted activity bar per row.
_LOD_MERGE_PX            = 6.0    # Coarse LOD: merge segments closer than this many scene-px.
_ACTIVITY_ALPHA          = 160    # Alpha for the micro-LOD activity-presence bar.
_INTERVAL_MIN_PX         = 0.5    # Skip sub-pixel interval bars (avoids merge artefacts).
_HOVER_BISECT_MARGIN     = 3      # Neighbour scan window used in hoverMoveEvent bisect lookup.
# Inline segment text is only rendered near 1:1 zoom; zoomed-out views keep
# bars only for performance, especially at far-right large coordinates.
# Number of bins used when pre-computing a coarse LOD summary at parse time.
# The summary is stored in BtfTrace and replaces O(N_segs) _lod_reduce calls
# with an O(4096) worst-case iteration during fit-to-view rebuilds.
_LOD_SUMMARY_BINS        = 4096
# Second-level coarse summary used for deep zoom-out rebuilds.
_LOD_SUMMARY_BINS_ULTRA  = 1024
# Orthogonal scroll culling: keep at least this many rows/cols beyond the
# viewport so fast vertical scrolling does not trigger a full rebuild every
# few hundred pixels (critical for traces with hundreds of task rows).
_ORTH_BUF_MIN_ROWS        = 40
_ORTH_BUF_VIEWPORT_MULT   = 3.0
_ORTH_BUF_LARGE_TASKS     = 256   # reduce orth margin above this task count
_ORTH_BUF_HUGE_TASKS      = 768
_AUTO_EXPAND_CORES_MAX    = 8     # match web TimelinePanel.vue; larger SMP traces start collapsed
_MAX_FINE_SEGS_PER_ROW    = 512   # fall back to LOD summary above this per row
_ZOOM_DEBOUNCE_MS         = 60
_ZOOM_DEBOUNCE_LARGE_MS   = 120
_ZOOM_DEBOUNCE_HUGE_MS    = 160
# Pan-rebuild timers: heartbeat polls while scrolling; min interval caps how
# often an in-flight scroll may trigger scene.clear()+rebuild.
_PAN_HEARTBEAT_MS         = 100
_PAN_HEARTBEAT_MIN_REBUILD_MS = 180
_PAN_ORTH_URGENT_REBUILD_MS   = 40   # faster rebuild when viewport outruns orth margin
_PAN_SETTLE_MS            = 120
_NAV_SCROLL_DEBOUNCE_MS   = 120
_NAV_SCROLL_ACTIVE_MS     = 40    # faster minimap refresh while panning
_WINDOW_SHIFT_MIN_MS      = 150   # throttle sliding-window rebuilds at trace edges
# Never draw grid lines closer than this (px); dense lines read as solid gray.
_MIN_GRID_SPACING_PX      = 12.0
# Extra scene extent on the task axis so the last row clears scrollbar tracks.
TIMELINE_SCROLL_GUTTER   = 12
# Gap between the timeline pane and the CPU-load splitter handle (px).
TIMELINE_SPLITTER_GAP    = 4

# ---- Cursors --------------------------------------------------------------
_MAX_CURSORS         = 8  # Hard upper bound - must equal len(_CURSOR_COLORS).
_DEFAULT_MAX_CURSORS = 4  # Default number of simultaneously visible cursors.

# Portable session JSON (shared with BTFViewer/web sessionPortable.js)
SESSION_PORTABLE_VERSION = 3
_PORTABLE_FIND_MODES = (
    "contains", "exact", "regex", "migrations",
    "sti", "intervals", "lifecycle", "pointers",
)

# Canonical portable view-state fields (schema v3) — the single schema
# shared by the standalone Session export/import and the .btfw
# state/view.json member. Defined once so Session and Workspace never grow
# independent field lists.
PORTABLE_VIEW_STATE_KEYS = (
    "version", "traceName", "cursors", "marks", "markNextId",
    "timelineViewport", "timelineOptions", "tabFilters",
    "findQuery", "findMode", "pinnedHighlightKey", "scopeToCursors",
    "openPlot", "statsSectionCollapsed",
)

# A subset that only the modern portable schema has — legacy Desktop
# workspace state (trace_name / viewport_desktop, pre-unification) never
# sets any of these, even though it may share the same ``version`` number.
_PORTABLE_VIEW_STATE_MARKERS = (
    "timelineViewport", "timelineOptions", "tabFilters",
    "findQuery", "statsSectionCollapsed",
)

def _workspace_has_portable_view_state(view) -> bool:
    """True if a ``.btfw`` ``state/view.json`` dict uses the modern
    portable Session schema rather than the legacy reduced Desktop
    workspace schema. Detection must be field-based: legacy Desktop
    workspace state may report ``version == SESSION_PORTABLE_VERSION`` too."""
    return isinstance(view, dict) and any(
        key in view for key in _PORTABLE_VIEW_STATE_MARKERS)

def _snapshot_tab_filters(scene) -> dict:
    """Per-tab legend filter state (portable session + tab_view rc).

    Heatmap spotlight is ephemeral — never persist taskFilterKeys / label.
    """
    return {
        "taskFilterText": scene._task_filter_q or "",
        "migratedOnlyFilter": bool(scene._migrated_only_filter),
        "taskFilterKeys": None,
        "heatmapFilterLabel": None,
        "coreFilterKeys": sorted(scene._core_filter_keys) if scene._core_filter_keys else None,
    }

def _sanitize_tab_filters(src) -> Optional[dict]:
    if not isinstance(src, dict):
        return None
    core_keys = src.get("coreFilterKeys")
    core_keys = [c for c in core_keys if isinstance(c, str)] if isinstance(core_keys, list) else None
    return {
        "taskFilterText": str(src.get("taskFilterText") or ""),
        "migratedOnlyFilter": bool(src.get("migratedOnlyFilter")),
        # Heatmap drill-down is session-ephemeral: opening a trace always
        # shows all tasks (ignore legacy rc / portable JSON keys).
        "taskFilterKeys": None,
        "heatmapFilterLabel": None,
        "coreFilterKeys": core_keys or None,
    }
_META_KEY_RE = re.compile(r"^[\w.-]+$")
_MAX_FIND_REGEX_LEN = 200
_CURSOR_COLORS = [
    "#FF4444",  # 1 red
    "#44FF88",  # 2 green
    "#4499FF",  # 3 blue
    "#FFAA22",  # 4 amber
    "#FF44FF",  # 5 magenta
    "#44FFFF",  # 6 cyan
    "#FFFF44",  # 7 yellow
    "#CC44FF",  # 8 purple
]
# Darker, saturated variants for light backgrounds (timeline rows are white/light gray).
_CURSOR_COLORS_LIGHT = [
    "#C62828",  # 1 red
    "#2E7D32",  # 2 green
    "#1565C0",  # 3 blue
    "#E65100",  # 4 amber
    "#8E24AA",  # 5 magenta
    "#00838F",  # 6 cyan
    "#F9A825",  # 7 yellow
    "#6A1B9A",  # 8 purple
]

def _cursor_colors(is_dark: bool = True) -> list:
    return _CURSOR_COLORS if is_dark else _CURSOR_COLORS_LIGHT

# ---- Task colour palette --------------------------------------------------
# 16-colour cycle used to distinguish tasks (hex RGB strings).
_PALETTE = [
    "#4E9AF1", "#F1884E", "#4EF188", "#F14E9A",
    "#9A4EF1", "#F1D94E", "#4EF1D9", "#F14E4E",
    "#88C057", "#C057C0", "#57C0C0", "#C09057",
    "#7B68EE", "#EE687B", "#68EE7B", "#EEB468",
]

# Okabe-Ito 8-colour palette - distinguishable for deuteranopia / protanopia.
_PALETTE_COLORBLIND = [
    "#0072B2",  # blue
    "#E69F00",  # orange
    "#009E73",  # green
    "#CC79A7",  # pink
    "#56B4E9",  # sky blue
    "#D55E00",  # vermilion
    "#F0E442",  # yellow
    "#000000",  # black
]

# Same palette, black swapped for white — pure black is invisible against a
# dark timeline/CPU-load background, so dark mode needs its own variant.
_PALETTE_COLORBLIND_DARK = _PALETTE_COLORBLIND[:-1] + ["#FFFFFF"]

@dataclass
class _RenderRuntimeState:
    """Process-local mutable render toggles and cache-affecting state."""

    colorblind_active: bool = False
    is_dark: bool = True

_RENDER_RUNTIME = _RenderRuntimeState()

# Colour map for core header dots.
# Core dot / header colors - 16 hand-picked distinct hues that cycle for
# more than 16 cores.  Index by numeric core ID extracted from "Core_N".
_CORE_PALETTE = [
    "#FF9933",  # 0  orange
    "#33BBFF",  # 1  sky blue
    "#66FF88",  # 2  lime green
    "#FF66AA",  # 3  pink
    "#FFEE44",  # 4  yellow
    "#BB77FF",  # 5  purple
    "#44FFEE",  # 6  cyan
    "#FF5555",  # 7  red
    "#AADDFF",  # 8  light blue
    "#FFBB55",  # 9  amber
    "#88FF44",  # 10 yellow-green
    "#FF88DD",  # 11 lavender-pink
    "#55DDBB",  # 12 teal
    "#FFAA77",  # 13 peach
    "#99BBFF",  # 14 periwinkle
    "#DDFF77",  # 15 chartreuse
]

# ---------------------------------------------------------------------------
# SVG icon helpers
# ---------------------------------------------------------------------------

# Qt SVG logs ``qt.svg.draw: The requested buffer size is too big, ignoring``
# when an offscreen filter/opacity buffer exceeds ~16383 px on an edge.
_SVG_RASTER_MAX_EDGE = 4096


def _svg_raster_plan(
    svg,
    *,
    dest_w: Optional[int] = None,
    dest_h: Optional[int] = None,
    scale: float = 1.0,
    max_edge: int = _SVG_RASTER_MAX_EDGE,
) -> Tuple[Optional["QSvgRenderer"], int, int, float]:
    """Return ``(renderer, out_w, out_h, user_scale)`` or a null renderer."""
    data = svg.encode("utf-8") if isinstance(svg, str) else bytes(svg or b"")
    renderer = QSvgRenderer(QByteArray(data))
    if not renderer.isValid():
        return None, 1, 1, 1.0
    nat = renderer.defaultSize()
    nw = max(1, int(nat.width()) if nat.width() > 0 else 1)
    nh = max(1, int(nat.height()) if nat.height() > 0 else 1)
    sx = float(scale) if scale else 1.0
    if sx <= 0:
        sx = 1.0
    out_w = max(1, int(dest_w) if dest_w else int(round(nw * sx)))
    out_h = max(1, int(dest_h) if dest_h else int(round(nh * sx)))
    cap = max(16, int(max_edge))
    longest = max(out_w, out_h)
    if longest > cap:
        shrink = cap / float(longest)
        out_w = max(1, int(round(out_w * shrink)))
        out_h = max(1, int(round(out_h * shrink)))
    return renderer, out_w, out_h, out_w / float(nw)


def rasterize_svg_image(
    svg,
    *,
    dest_w: Optional[int] = None,
    dest_h: Optional[int] = None,
    scale: float = 1.0,
    max_edge: int = _SVG_RASTER_MAX_EDGE,
    fill: Optional["QColor"] = None,
) -> Tuple["QImage", float]:
    """Render *svg* onto a ``QImage`` (no screen-compatible pixmap DC).

    ``QPainter(QPixmap)`` on Windows allocates a dummy HWND for a screen DC,
    which flashes a tiny window. AI log mermaid refresh hits this every round.
    """
    renderer, out_w, out_h, user_scale = _svg_raster_plan(
        svg, dest_w=dest_w, dest_h=dest_h, scale=scale, max_edge=max_edge)
    empty = QImage()
    if renderer is None:
        return empty, 1.0
    img = QImage(out_w, out_h, QImage.Format.Format_ARGB32_Premultiplied)
    if img.isNull():
        return empty, user_scale
    if fill is None:
        img.fill(Qt.GlobalColor.transparent)
    else:
        img.fill(fill)
    painter = QPainter(img)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    renderer.render(painter, QRectF(0, 0, float(out_w), float(out_h)))
    painter.end()
    return img, user_scale


def rasterize_svg_pixmap(
    svg,
    *,
    dest_w: Optional[int] = None,
    dest_h: Optional[int] = None,
    scale: float = 1.0,
    max_edge: int = _SVG_RASTER_MAX_EDGE,
    fill: Optional["QColor"] = None,
) -> Tuple["QPixmap", float]:
    """Render *svg* into a pixmap with an explicit pixel size.

    Returns ``(pixmap, user_scale)`` where *user_scale* maps SVG user units to
    pixmap pixels (for hit-testing). Caps the long edge so Qt never allocates
    a huge SVG raster buffer. Paints on a ``QImage`` first so Windows does not
    create a dummy window for a screen-compatible pixmap DC.
    """
    img, user_scale = rasterize_svg_image(
        svg, dest_w=dest_w, dest_h=dest_h, scale=scale, max_edge=max_edge, fill=fill)
    if img.isNull():
        return QPixmap(), user_scale
    return QPixmap.fromImage(img), user_scale


def _svg_icon(path_data: str, color: str = "#9E9E9E", size: int = 16) -> "QIcon":
    """Build a QIcon from an SVG path string (16x16 viewBox by default)."""
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 16 16"><path fill="{color}" fill-rule="evenodd" d="{path_data}"/></svg>'
    )
    return QIcon(_screen_svg_pixmap(svg, size))

def _tool_icon(path_data: str, tokens, size: int = 17) -> "QIcon":
    """The icon of a toolbar button: plain, checked and unavailable."""
    icon = QIcon()
    for color, mode, state in (
            (tokens["icon_tint"], QIcon.Mode.Normal, QIcon.State.Off),
            (tokens["accent_ui"], QIcon.Mode.Normal, QIcon.State.On),
            (tokens["disabled"], QIcon.Mode.Disabled, QIcon.State.Off),
            (tokens["disabled"], QIcon.Mode.Disabled, QIcon.State.On)):
        svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">'
               f'<path fill="{color}" fill-rule="evenodd" d="{path_data}"/></svg>')
        icon.addPixmap(_screen_svg_pixmap(svg, size), mode, state)
    return icon

def _svg_pixmap(path_data: str, color: str = "#9E9E9E", size: int = 16) -> QPixmap:
    """Rasterise an SVG path to a pixmap (for QLabel icons)."""
    return _svg_icon(path_data, color, size).pixmap(QSize(size, size))

def _svg_icon_markup(inner: str, size: int = 16) -> "QIcon":
    """Build a QIcon from raw SVG markup (supports stroke icons)."""
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 16 16">{inner}</svg>'
    )
    return QIcon(_screen_svg_pixmap(svg, size))


def _screen_raster_ratio() -> float:
    """Device-pixel-ratio to rasterise icons at so they stay crisp on HiDPI
    (a plain size×size bitmap is upscaled by the compositor and blurs)."""
    try:
        scr = QApplication.primaryScreen()
        r = float(scr.devicePixelRatio()) if scr is not None else 1.0
    except Exception:
        r = 1.0
    # Bitmap headroom even on 1x displays; cap so 3x screens don't over-allocate.
    return max(2.0, min(3.0, r if r > 0 else 1.0))


def _screen_svg_pixmap(svg: str, size: int) -> QPixmap:
    """*svg* as a pixmap of *size* logical pixels, with all the pixels that a
    HiDPI screen has for it."""
    return QPixmap(_drawn_svg_pixmap(svg, size, _screen_raster_ratio()))   # for the caller to change


@functools.lru_cache(maxsize=512)
def _drawn_svg_pixmap(svg: str, size: int, ratio: float) -> QPixmap:
    """The same few icons are asked for again and again."""
    px = max(1, int(round(size * ratio)))
    pm, _ = rasterize_svg_pixmap(svg, dest_w=px, dest_h=px)
    if not pm.isNull():
        pm.setDevicePixelRatio(ratio)
    return pm


# Glyphs of the app stylesheet, stroked on a 16-unit box (Rust: ``chevron``,
# ``cross`` and the tick of ``check_at``).
_QSS_GLYPHS: Dict[str, Tuple[str, float]] = {
    "down": ("M3.5 6l4.5 4.5L12.5 6", 1.6),
    "up": ("M3.5 10L8 5.5l4.5 4.5", 1.6),
    "right": ("M6 3.5l4.5 4.5L6 12.5", 1.6),
    "left": ("M10 3.5L5.5 8l4.5 4.5", 1.6),
    "check": ("M3.4 8.4l3 3 6.2-6.6", 2.1),
    "dash": ("M4 8h8", 2.1),
    "dot": ("M8 8h0.01", 6.0),
    "close": ("M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2", 1.6),
    "send": ("M8 14V2.5M3.2 7.2L8 2.4l4.8 4.8", 1.8),
    "undo": ("M5.2 2.3L2 5.5l3.2 3.2M2 5.5h8a3.5 3.5 0 0 1 0 7H5.5", 1.5),
    "search": ("M7 11.2a4.2 4.2 0 1 0 0-8.4 4.2 4.2 0 0 0 0 8.4zM10.2 10.2l3.4 3.4", 1.5),
    "grip-h": ("M2 8h12", 3.0),
    "grip-v": ("M8 2v12", 3.0),
}
_QSS_IMAGE_DIR: Optional[str] = None
_QSS_IMAGES: Dict[str, str] = {}


def _qss_image(glyph: str, color: str, size: int = 12) -> str:
    """``url(...)`` of a glyph for a Qt stylesheet, which takes only files.

    The files are drawn once per color and size, into a folder that goes away
    with the process.
    """
    global _QSS_IMAGE_DIR
    name = f"{glyph}-{color.lstrip('#').lower()}-{size}"
    url = _QSS_IMAGES.get(name)
    if url is not None:
        return url
    if _QSS_IMAGE_DIR is None:
        _QSS_IMAGE_DIR = tempfile.mkdtemp(prefix="btfviewer-ui-")
        atexit.register(_drop_qss_images)
        QDir.addSearchPath("btfui", _QSS_IMAGE_DIR)
    svg = _glyph_svg(glyph, color, size)
    for factor, suffix in ((1, ""), (2, "@2x"), (3, "@3x")):
        img, _ = rasterize_svg_image(svg, dest_w=size * factor, dest_h=size * factor)
        img.save(os.path.join(_QSS_IMAGE_DIR, f"{name}{suffix}.png"), "PNG")
    url = _QSS_IMAGES[name] = f"url(btfui:{name}.png)"
    return url


def _glyph_svg(glyph: str, color: str, size: int) -> str:
    path, width = _QSS_GLYPHS[glyph]
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 16 16">'
        f'<path d="{path}" fill="none" stroke="{color}" stroke-width="{width}"'
        ' stroke-linecap="round" stroke-linejoin="round"/></svg>')


def _glyph_icon(glyph: str, color: str, size: int = 12, disabled: str = "") -> "QIcon":
    """One of :data:`_QSS_GLYPHS` as an icon; *disabled* is its color on a
    button that is, which some styles hardly make another."""
    icon = QIcon(_screen_svg_pixmap(_glyph_svg(glyph, color, size), size))
    if disabled:
        icon.addPixmap(_screen_svg_pixmap(_glyph_svg(glyph, disabled, size), size), QIcon.Mode.Disabled)
    return icon


def _drop_qss_images() -> None:
    """Take the files of :func:`_qss_image` away. ``os._exit`` skips
    ``atexit``, so the app also calls this itself."""
    if _QSS_IMAGE_DIR is not None:
        shutil.rmtree(_QSS_IMAGE_DIR, ignore_errors=True)


def _qss_pad(px: int, height: int, extra: int = 0) -> int:
    """Padding above and below a line of text that makes a control *height*
    pixels high with its border; *extra* is what the control adds itself."""
    fm = QFontMetrics(_application_ui_font(px))
    return max(1, (height - 2 - extra - fm.height()) // 2)


def _rail_glyph_icon(
    inner: str, color: str = "#9E9E9E", size: int = 18, opacity: float = 1.0,
) -> "QIcon":
    """QIcon from a 24-viewBox stroke glyph — 1:1 with the web App.vue sidebar
    SVGs (``fill:none; stroke:currentColor; stroke-width:1.8``; round caps).
    Rasterised at the screen DPR so the thin strokes stay sharp.

    ``opacity`` < 1 fades the glyph (used for a disabled rail button — a
    QToolButton with a stylesheet no longer gets Qt's auto-generated grey
    disabled pixmap, so the fade has to be baked into the icon)."""
    ratio = _screen_raster_ratio()
    px = max(1, int(round(size * ratio)))
    op = "" if opacity >= 1.0 else f' opacity="{max(0.0, opacity):g}"'
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" '
        f'viewBox="0 0 24 24"><g fill="none" stroke="{color}" stroke-width="1.8" '
        f'stroke-linecap="round" stroke-linejoin="round"{op}>{inner}</g></svg>'
    )
    pm, _ = rasterize_svg_pixmap(svg, dest_w=px, dest_h=px)
    if not pm.isNull():
        pm.setDevicePixelRatio(ratio)
    return QIcon(pm)


# Sidebar rail glyphs — copied verbatim from web/src/App.vue (.icon-rail /
# .activity-rail <svg> contents) so both apps show the exact same icons.
_RG_STATS    = '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>'
_RG_MARKS    = '<path d="M6 3h12v18l-6-4-6 4z"/>'
_RG_FIND     = '<circle cx="11" cy="11" r="7"/><path d="M21 21l-4.3-4.3"/>'
_RG_LEGEND   = ('<circle cx="5" cy="6" r="1.6"/><circle cx="5" cy="12" r="1.6"/>'
                '<circle cx="5" cy="18" r="1.6"/><path d="M10 6h11M10 12h11M10 18h11"/>')
_RG_AI       = ('<path d="M12 3l1.8 4.9L19 9.6l-4.2 2.4L14 17l-2-3.6L8 17l.2-5'
                '-4.2-2.4 5.2-1.7z"/>')
_RG_HEATMAP  = ('<rect x="3.5" y="3.5" width="7" height="7" rx="1"/>'
                '<rect x="13.5" y="3.5" width="7" height="7" rx="1"/>'
                '<rect x="3.5" y="13.5" width="7" height="7" rx="1"/>'
                '<rect x="13.5" y="13.5" width="7" height="7" rx="1"/>')
_RG_ANALYSIS = ('<path d="M9 3h6M10 3v5l-5 9.2A2 2 0 0 0 6.8 20h10.4a2 2 0 0 0 '
                '1.8-2.8L14 8V3"/>')
_RG_NOTEBOOK = ('<path d="M6 3h11a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6a2 2 0 0 1-2-2V5'
                'a2 2 0 0 1 2-2z"/><path d="M4 8h3M4 12h3M4 16h3M10 8h5M10 12h5"/>')
_RG_COMPARE  = ('<circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="6" r="2.5"/>'
                '<path d="M6 15.5V9a3 3 0 0 1 3-3h4M18 8.5V15a3 3 0 0 1-3 3h-4"/>'
                '<path d="m11 4 2 2-2 2M13 20l-2-2 2-2"/>')
_RG_SNAPSHOT = ('<path d="M3 8a2 2 0 0 1 2-2h2.5l1.6-2h5.8L18.5 6H19a2 2 0 0 1 2 2v9'
                'a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><circle cx="12" cy="12.5" r="3.5"/>')
_RG_HELP     = ('<circle cx="12" cy="12" r="9"/>'
                '<path d="M9.6 9.2a2.4 2.4 0 0 1 4.7.6c0 1.6-2.3 2-2.3 3.4"/>'
                '<path d="M12 17h.01"/>')
_RG_SETTINGS = ('<circle cx="12" cy="12" r="3"/>'
                '<path d="M19.4 13a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1'
                'a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 0 1-4 0v-.2'
                'a1.7 1.7 0 0 0-1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1'
                'a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 0 1 0-4h.2'
                'a1.7 1.7 0 0 0 1.5-1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1'
                'a1.7 1.7 0 0 0 1.9.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 0 1 4 0v.2'
                'a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1'
                'a1.7 1.7 0 0 0-.3 1.9V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 0 1 0 4h-.2'
                'a1.7 1.7 0 0 0-1.4 1z"/>')
# Lucide panel-right-close / panel-right-open — the modern "hide side panel" glyph.
_RG_COLLAPSE = ('<rect x="3" y="3" width="18" height="18" rx="2"/>'
                '<path d="M15 3v18"/><path d="m8 9 3 3-3 3"/>')
_RG_EXPAND   = ('<rect x="3" y="3" width="18" height="18" rx="2"/>'
                '<path d="M15 3v18"/><path d="m10 15-3-3 3-3"/>')

def _stats_chevron_icon(collapsed: bool, is_dark: bool = True) -> QIcon:
    """Chevron for statistics section headers (matches web StatisticsPanel)."""
    color = "#9E9E9E" if is_dark else "#666666"
    if collapsed:
        inner = (
            f'<polyline points="5,3 11,8 5,13" fill="none" stroke="{color}" '
            f'stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>'
        )
    else:
        inner = (
            f'<polyline points="3,5 8,11 13,5" fill="none" stroke="{color}" '
            f'stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>'
        )
    return _svg_icon_markup(inner, size=10)

# Icon path data (16x16 viewBox, single-path SVG outlines).
# Toolbar glyphs: keep in sync with web/src/utils/toolbarIcons.js.
_IC_OPEN   = ("M1 3.5A1.5 1.5 0 0 1 2.5 2h2.764c.958 0 1.76.56 2.311 1.184C7.985 3.648 8.48 4 9 4h4.5A1.5 1.5 0 0 1 15 5.5v.64c.57.265.94.876.856 1.546l-.64 5.124A2.5 2.5 0 0 1 12.733 15H3.267a2.5 2.5 0 0 1-2.483-2.19l-.64-5.124A1.5 1.5 0 0 1 1 6.14V3.5z"
              "M2 6h12v-.5a.5.5 0 0 0-.5-.5H9c-.964 0-1.71-.629-2.174-1.154C6.374 3.334 5.82 3 5.264 3H2.5a.5.5 0 0 0-.5.5V6z"
              "m-.367 1a.5.5 0 0 0-.496.562l.64 5.124A1.5 1.5 0 0 0 3.267 14h9.466a1.5 1.5 0 0 0 1.49-1.314l.64-5.124A.5.5 0 0 0 14.367 7H1.633z")
_IC_SAVE     = "M2 1a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V4.5L11.5 1H2zm2 1h5v3H4V2zm4 8a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zM3 10h10v4H3v-4z"
_IC_SAVE_SVG = ("M7.5 1a.5.5 0 0 1 .5.5v8.793l2.146-2.147a.5.5 0 0 1 .708.708l-3 3"
                "a.5.5 0 0 1-.708 0l-3-3a.5.5 0 0 1 .708-.708L7 10.293V1.5a.5.5 0 0 1 .5-.5z"
                "M2.5 13a.5.5 0 0 1 .5-.5h10a.5.5 0 0 1 0 1H3a.5.5 0 0 1-.5-.5z")
# Perfetto / Chrome Trace JSON (document with timeline ticks). Keep in sync with
# web/src/utils/toolbarIcons.js.
_IC_PERFETTO = (
    "M2.5 2A1.5 1.5 0 0 0 1 3.5v9A1.5 1.5 0 0 0 2.5 14h11a1.5 1.5 0 0 0 1.5-1.5"
    "v-9A1.5 1.5 0 0 0 13.5 2h-11zm0 1h11a.5.5 0 0 1 .5.5V5H2V3.5a.5.5 0 0 1 .5-.5z"
    "M2 6h12v6.5a.5.5 0 0 1-.5.5h-11a.5.5 0 0 1-.5-.5V6zm2 1.5v1h2v-1H4zm3 0v1h2v-1H7z"
    "m3 0v1h2v-1h-2zM4 10v1h5v-1H4z"
)
# Unified Export (tray + up arrow). Keep in sync with web/src/utils/toolbarIcons.js
# ``exportOut``.
_IC_EXPORT_OUT = (
    "M8 1a.5.5 0 0 1 .354.146l3 3a.5.5 0 0 1-.708.708L8.5 2.707V10.5a.5.5 0 0 1-1 0"
    "V2.707L5.354 4.854a.5.5 0 1 1-.708-.708l3-3A.5.5 0 0 1 8 1zM3 9.5a.5.5 0 0 1 .5.5"
    "v3a.5.5 0 0 0 .5.5h8a.5.5 0 0 0 .5-.5v-3a.5.5 0 0 1 1 0v3A1.5 1.5 0 0 1 12 15H4"
    "a1.5 1.5 0 0 1-1.5-1.5v-3a.5.5 0 0 1 .5-.5z"
)
# Cursor-range BTF slice (crop). Keep in sync with web/src/utils/toolbarIcons.js.
_IC_EXPORT_SLICE = (
    "M3.5 1A1.5 1.5 0 0 0 2 2.5v3h1v-3a.5.5 0 0 1 .5-.5h3v-1h-3zm6 0v1h3a.5.5 0 0 1"
    " .5.5v3h1v-3A1.5 1.5 0 0 0 12.5 1h-3zM2 10.5v3A1.5 1.5 0 0 0 3.5 15h3v-1h-3a.5.5"
    " 0 0 1-.5-.5v-3H2zm11 0v3a.5.5 0 0 1-.5.5h-3v1h3a1.5 1.5 0 0 0 1.5-1.5v-3h-1z"
    "M5 5h6v6H5V5z"
)
_IC_COPY   = "M4 1.5H3a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V3.5a2 2 0 0 0-2-2h-1v1h1a1 1 0 0 1 1 1V14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1h1v-1zM5 0h6a1 1 0 0 1 1 1v3H4V1a1 1 0 0 1 1-1z"
_IC_SHOT   = ("M3 3.5A1.5 1.5 0 0 1 4.5 2h7A1.5 1.5 0 0 1 13 3.5V5h1a1 1 0 0 1 1 1v6.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 12.5V6a1 1 0 0 1 1-1h1V3.5zm1 0V5h8V3.5a.5.5 0 0 0-.5-.5h-7a.5.5 0 0 0-.5.5z"
                "M8 7a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z")
_IC_HORIZ  = "M1 4h14v2H1zm0 4h14v2H1zm0 4h14v2H1z"
_IC_VERT   = "M3 1h2v14H3zm4 0h2v14H7zm4 0h2v14h-2z"
_IC_ZIN    = "M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM6 5v1.5H4.5v1H6V9h1V7.5h1.5v-1H7V5H6z"
_IC_ZOUT   = "M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM4 6h5v1H4V6z"
_IC_FIND   = ("M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1"
              "zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9z")
_IC_FIT    = "M1.5 1h5v1h-4v4h-1V1.5a.5.5 0 0 1 .5-.5zm13 0a.5.5 0 0 1 .5.5V6h-1V2h-4V1h4.5zM1 10h1v4h4v1H1.5a.5.5 0 0 1-.5-.5V10zm14 0v4.5a.5.5 0 0 1-.5.5H10v-1h4v-4h1z"
_IC_CURSOR = "M1 1l5 12 2-4 4 4 1-1-4-4 4-2L1 1z"
_IC_MARK   = "M3 2a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v12.5a.5.5 0 0 1-.777.416L8 12.101l-4.223 2.815A.5.5 0 0 1 3 14.5V2z"
_IC_CLEAR  = "M2 2.5l.5-.5 5.5 5.5 5.5-5.5.5.5L8.5 8 14 13.5l-.5.5L8 8.5 2.5 14l-.5-.5L7.5 8 2 2.5z"
_IC_FILTER = "M1.5 2h13a.5.5 0 0 1 .4.8L10 9.2V14a.5.5 0 0 1-.72.45l-3-1.5A.5.5 0 0 1 6 12.5V9.2L1.1 2.8A.5.5 0 0 1 1.5 2z"
# Snapshot editor. The filled ones are in the style of the main toolbar.
_IC_SNAP_TEXT = "M3 2h10v1.5H9.25V13h-2.5V3.5H3V2z"
# Not in this app: btf-viewer takes it from here (BTFViewer-Rust/tools/gen_icons.py).
_IC_SNAP_TRASH = (
    "M6.5 1a1 1 0 0 0-1 1v.5H2.5a.5.5 0 0 0 0 1H3V13a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2V3.5h.5"
    "a.5.5 0 0 0 0-1H10.5V2a1 1 0 0 0-1-1h-3zm0 1.5V2h3v.5h-3zM6 5.5a.5.5 0 0 1 1 0v6"
    "a.5.5 0 0 1-1 0v-6zm3 0a.5.5 0 0 1 1 0v6a.5.5 0 0 1-1 0v-6z"
)
_IC_SNAP_SELECT    = "M3 2.2l8.4 4.9-3.5.9 2.1 4.6-1.7.8-2.1-4.6-2.5 2.6z"
_IC_SNAP_HIGHLIGHT = (
    "M11.2 1.3a1 1 0 0 0-1.4 0L4.5 6.6 3 8.1V11h2.9l1.5-1.5 5.3-5.3a1 1 0 0 0 0-1.4l-1.5-1.5z"
    "M3 12h6v1H3z"
)
_IC_SNAP_BADGE = (
    "M8 0a8 8 0 1 0 0 16A8 8 0 0 0 8 0zm0 1.6a6.4 6.4 0 1 1 0 12.8A6.4 6.4 0 0 1 8 1.6z"
    "M8.9 4.2v7.3H7.6V6.1l-1.2.7-.5-1.1 2-1.5z"
)
_IC_SNAP_CROP = (
    "M4 1v3H1v1h3v6a1 1 0 0 0 1 1h6v3h1v-3h3v-1h-3V5a1 1 0 0 0-1-1H5V1H4z"
    "M5 5h6v6H5V5z"
)


def _snap_filled(d: str) -> str:
    return f'<path fill="currentColor" fill-rule="evenodd" d="{d}"/>'


def _snap_line(d: str, more: str = "") -> str:
    """Markup of an icon drawn with one thin line."""
    return ('<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" '
            f'stroke-linejoin="round" d="{d}"/>{more}')


#: Markup by tool and command. Keep in sync with web/src/utils/snapshotEditorIcons.js
#: and BTFViewer-Rust/crates/btf-viewer/src/snapshot_editor.rs.
_SNAP_ICONS = {
    'select':    _snap_filled(_IC_SNAP_SELECT),
    'arrow':     _snap_line("M2.8 13.2 13 3M6.8 2.8h6.4v6.4"),
    'dblarrow':  _snap_line("M3 13 13 3M8.4 2.8h4.8v4.8M7.6 13.2H2.8V8.4"),
    'line':      _snap_line("M2.8 13.2 13.2 2.8"),
    'rect':      _snap_line("M3.6 3h8.8a1.6 1.6 0 0 1 1.6 1.6v6.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 11.4V4.6A1.6 1.6 0 0 1 3.6 3z"),
    'circle':    _snap_line("M14 8a6 5 0 0 1-12 0 6 5 0 0 1 12 0z"),
    'text':      _snap_filled(_IC_SNAP_TEXT),
    'highlight': _snap_filled(_IC_SNAP_HIGHLIGHT),
    'badge':     _snap_filled(_IC_SNAP_BADGE),
    'blur':      _snap_line(
        "M3.6 2h8.8A1.6 1.6 0 0 1 14 3.6v8.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 12.4V3.6A1.6 1.6 0 0 1 3.6 2z",
        '<path fill="currentColor" d="M4.4 4.4h2.4v2.4H4.4zM9.2 4.4h2.4v2.4H9.2zM6.8 6.8h2.4v2.4H6.8zM4.4 9.2h2.4v2.4H4.4zM9.2 9.2h2.4v2.4H9.2z"/>'),
    'crop':      _snap_filled(_IC_SNAP_CROP),
    'undo':      _snap_line("M5.6 3 2.6 6l3 3M2.8 6h6.6a3.7 3.7 0 0 1 0 7.4H6"),
    'redo':      _snap_line("M10.4 3l3 3-3 3M13.2 6H6.6a3.7 3.7 0 0 0 0 7.4H10"),
    'trash':     _snap_line("M2.8 4.2h10.4M6.2 4V2.6h3.6V4M4.2 4.4l.6 9h6.4l.6-9M6.8 7v3.8M9.2 7v3.8"),
    'help':      _snap_line("M14.2 8A6.2 6.2 0 1 1 1.8 8a6.2 6.2 0 0 1 12.4 0zM6.2 6.4a1.8 1.8 0 1 1 2.6 1.6c-.6.3-.8.6-.8 1.2M8 11.4v.1"),
    'duplicate': _snap_line("M6.9 5.5h5.2a1.4 1.4 0 0 1 1.4 1.4v5.2a1.4 1.4 0 0 1-1.4 1.4H6.9a1.4 1.4 0 0 1-1.4-1.4V6.9a1.4 1.4 0 0 1 1.4-1.4zM3.4 10.4a1.3 1.3 0 0 1-.9-1.2V3.9a1.4 1.4 0 0 1 1.4-1.4h5.3c.6 0 1 .4 1.2.9"),
    'pipette':   _snap_line("M10.4 2.6a2.1 2.1 0 0 1 3 3L6.6 12.4l-3.4.9.8-3.4zM8.6 4.2l3.2 3.2"),
    'back':      _snap_line("M8 2.2v7.6M4.8 6.8 8 10l3.2-3.2M3 13.4h10"),
    'backward':  _snap_line("M8 2.8v10M4.2 9.2 8 13l3.8-3.8"),
    'forward':   _snap_line("M8 13.2v-10M4.2 6.8 8 3l3.8 3.8"),
    'front':     _snap_line("M8 13.8V6.2M4.8 9.2 8 6l3.2 3.2M3 2.6h10"),
    'zoomin':    _snap_filled(_IC_ZIN),
    'zoomout':   _snap_filled(_IC_ZOUT),
    'copy':      _snap_filled(_IC_COPY),
    'save':      _snap_filled(_IC_SAVE),
}


def _snap_icon(name: str, color: str, size: int = 18, checked: str = "", gap: int = 0) -> "QIcon":
    """An icon of the snapshot editor; *checked* is its colour while pressed in,
    *gap* the space at its right, towards the name of the button."""
    def drawn(ink: str) -> QPixmap:
        svg = (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
            f'viewBox="0 0 16 16">{_SNAP_ICONS[name].replace("currentColor", ink)}</svg>'
        )
        pm = _screen_svg_pixmap(svg, size)
        if not gap:
            return pm
        # A copy beyond the right edge: what is there is transparent.
        ratio = pm.devicePixelRatio()
        img = pm.toImage().convertToFormat(QImage.Format.Format_ARGB32_Premultiplied)
        img = img.copy(0, 0, int(round((size + gap) * ratio)), img.height())
        img.setDevicePixelRatio(ratio)
        return QPixmap.fromImage(img)

    icon = QIcon(drawn(color))
    if checked:
        icon.addPixmap(drawn(checked), QIcon.Mode.Normal, QIcon.State.On)
    return icon


# The colours of the Snapshot Editor — byte-identical to the web
# editor's PRESET_COLORS (SnapshotEditor.vue) so both offer the same palette.
_SNAP_PRESET_COLORS = (
    '#ff4444', '#ff8800', '#ffdd00', '#44cc44', '#00bbff', '#4466ff', '#9944ff', '#ff44aa',
    '#ffffff', '#cccccc', '#888888', '#444444', '#000000',
    '#cc0000', '#cc5500', '#aa9900', '#007700', '#005588', '#002299', '#550099',
)
#: What the colours above are called.
_SNAP_COLOR_NAMES = (
    "Red", "Orange", "Yellow", "Green", "Sky blue", "Blue", "Purple", "Pink",
    "White", "Light gray", "Gray", "Dark gray", "Black",
    "Dark red", "Brown", "Olive", "Dark green", "Petrol", "Navy", "Violet",
)
#: Their order in the panel: a row of bright ones, a row of dark ones, the grays.
_SNAP_COLOR_ORDER = (0, 1, 2, 3, 4, 5, 6, 7, 13, 14, 15, 16, 17, 18, 19, 12, 8, 9, 10, 11)
_IC_LEGEND = "M1 2a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1V2zm5-1h8v1H6V1zm0 3h8v1H6V4zm-5 3a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1V7zm5-1h8v1H6V6zm0 3h8v1H6V9zm-5 3a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1v-2zm5-1h8v1H6v-1zm0 3h8v1H6v-1z"
_IC_TASK   = "M1 2.5A1.5 1.5 0 0 1 2.5 1h11A1.5 1.5 0 0 1 15 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 13.5v-11zM4 5.5h8v1H4v-1zm0 3h8v1H4v-1zm0 3h5v1H4v-1z"
_IC_CORE   = "M5 1v2H3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h2v2h1v-2h4v2h1v-2h2a2 2 0 0 0 2-2V5a2 2 0 0 0-2-2h-2V1h-1v2H6V1H5zm-2 4h10v6H3V5zm2 1v4h6V6H5z"
# Settings-dialog sidebar category glyphs (Bootstrap Icons: circle-half /
# display / columns-gap / robot, 16-viewBox).  Mirrored verbatim in
# web/src/components/SettingsDialog.vue NAV_ICONS — keep in sync.
_IC_SET_APPEARANCE = "M8 15A7 7 0 1 0 8 1v14zm0 1A8 8 0 1 1 8 0a8 8 0 0 1 0 16z"
_IC_SET_DISPLAY = "M0 4s0-2 2-2h12s2 0 2 2v6s0 2-2 2h-4c0 .667.083 1.167.25 1.5H11a.5.5 0 0 1 0 1H5a.5.5 0 0 1 0-1h.75c.167-.333.25-.833.25-1.5H2s-2 0-2-2V4z"
_IC_SET_LAYOUT = "M6 1v3H1V1h5zM1 0a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h5a1 1 0 0 0 1-1V1a1 1 0 0 0-1-1H1zm14 12v3h-5v-3h5zm-5-1a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h5a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1h-5zM6 8v7H1V8h5zM1 7a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h5a1 1 0 0 0 1-1V8a1 1 0 0 0-1-1H1zm14-6v7h-5V1h5zm-5-1a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h5a1 1 0 0 0 1-1V1a1 1 0 0 0-1-1h-5z"
_IC_SET_AI = "M6 12.5a.5.5 0 0 1 .5-.5h3a.5.5 0 0 1 0 1h-3a.5.5 0 0 1-.5-.5ZM3 8.062C3 6.76 4.235 5.765 5.53 5.886a26.58 26.58 0 0 0 4.94 0C11.765 5.765 13 6.76 13 8.062v1.157a.933.933 0 0 1-.765.935c-.845.147-2.34.346-4.235.346-1.895 0-3.39-.2-4.235-.346A.933.933 0 0 1 3 9.219V8.062Zm4.542-.827a.25.25 0 0 0-.217.068l-.92.9a24.767 24.767 0 0 1-1.871-.183.25.25 0 0 0-.068.495c.55.076 1.232.149 2.02.193a.25.25 0 0 0 .189-.071l.754-.736.847 1.71a.25.25 0 0 0 .404.062l.932-.97a25.286 25.286 0 0 0 1.922-.188.25.25 0 0 0-.068-.495c-.538.074-1.207.145-1.976.189a.25.25 0 0 0-.166.076l-.754.785-.842-1.7a.25.25 0 0 0-.182-.135ZM8.5 1.866a1 1 0 1 0-1 0V3h-2A4.5 4.5 0 0 0 1 7.5V8a1 1 0 0 0-1 1v2a1 1 0 0 0 1 1v1a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-1a1 1 0 0 0 1-1V9a1 1 0 0 0-1-1v-.5A4.5 4.5 0 0 0 10.5 3h-2V1.866ZM14 7.5V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7.5A3.5 3.5 0 0 1 5.5 4h5A3.5 3.5 0 0 1 14 7.5Z"
_IC_EXPAND     = "M3 1h1v14H3zM12 1h1v14h-1zM4 5l3 3-3 3zM12 5l-3 3 3 3z"
_IC_EXPAND_ALL = "M8 1l2.5 3h-2v3h-1V4H5.5zM8 15l-2.5-3h2v-3h1V12h2.5zM2 7.5h12v1H2z"
_IC_SECTIONS_EXPAND = "M8 2v5H3v1h5v5h1V8h5V7H9V2H8z"
_IC_SECTIONS_COLLAPSE = "M2 7h12v2H2z"
# Counter-clockwise arrow: reset statistics section order to catalogue default.
_IC_SECTIONS_RESET_ORDER = (
    "M8 1.25A6.75 6.75 0 1 0 14.75 8h-1.5A5.25 5.25 0 1 1 8 2.75V5.5L12 3 8 .5v.75z"
)
# Same circular arrow: refresh AI model list from GET /models.
_IC_REFRESH = _IC_SECTIONS_RESET_ORDER
# Thumbtack: outline (unpinned) and filled (pinned).
_IC_PIN = (
    "M8 1.25A2.75 2.75 0 0 1 10.75 4c0 .95-.48 1.78-1.2 2.27V13.5L8 11.8 6.45 13.5"
    "V6.27A2.75 2.75 0 0 1 5.25 4 2.75 2.75 0 0 1 8 1.25zm0 1.5A1.25 1.25 0 0 0 6.75 4"
    "c0 .5.28.93.7 1.15l.3.14v6.1l.25-.27.25.27V5.29l.3-.14c.42-.22.7-.65.7-1.15"
    "A1.25 1.25 0 0 0 8 2.75z"
)
_IC_PIN_FILLED = (
    "M8 1.25A2.75 2.75 0 0 1 10.75 4c0 .95-.48 1.78-1.2 2.27V13.5L8 11.8 6.45 13.5"
    "V6.27A2.75 2.75 0 0 1 5.25 4 2.75 2.75 0 0 1 8 1.25z"
)
_IC_1TO1     = ("M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1"
               "zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9z"
               "M3.5 4h1.5v5h-1.5z"        # left  "1" bar
               "M5.8 4.8h1.4v1.2H5.8z"     # ":"   top dot
               "M5.8 6.9h1.4v1.2H5.8z"     # ":"   bottom dot
               "M7.8 4h1.5v5H7.8z"         # right "1" bar
               )
_IC_CPU_LOAD = ("M1 11a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1v-3z"
                "M5 7a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V7z"
                "M9 3a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1V3z"
                "M13 1a1 1 0 0 1 1-1h1a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-1a1 1 0 0 1-1-1V1z")
_IC_HEATMAP = ("M1 1h4v4H1V1zm5 0h4v4H6V1zm5 0h4v4h-4V1z"
               "M1 6h4v4H1V6zm5 0h4v4H6V6zm5 0h4v4h-4V6z"
               "M1 11h4v4H1v-4zm5 0h4v4H6v-4zm5 0h4v4h-4v-4z")
_HEATMAP_CLEAR_SLASH = "#E24B4A"


def _heatmap_clear_icon(fg: str = "#9E9E9E", *, is_dark: bool = True) -> "QIcon":
    """Heatmap grid with a red prohibition slash — clear spotlight/filter."""
    outline = "#1E1E1E" if is_dark else "#FFFFFF"
    inner = (
        f'<path fill="{fg}" fill-rule="evenodd" d="{_IC_HEATMAP}"/>'
        f'<line x1="2" y1="14" x2="14" y2="2" stroke="{outline}" '
        f'stroke-width="3.4" stroke-linecap="round"/>'
        f'<line x1="2" y1="14" x2="14" y2="2" stroke="{_HEATMAP_CLEAR_SLASH}" '
        f'stroke-width="2" stroke-linecap="round"/>'
    )
    return _svg_icon_markup(inner)
_IC_CHORD = ("M8 1 A7 7 0 1 0 8 15 A7 7 0 1 0 8 1 Z"
             "M8 3.5 A4.5 4.5 0 1 0 8 12.5 A4.5 4.5 0 1 0 8 3.5 Z"
             "M4 6 L5 5 L12 10 L11 11 Z"
             "M11 5 L12 6 L5 11 L4 10 Z")
_IC_ANALYSIS = (
    "M2 1.5A.5.5 0 0 1 2.5 1h9A1.5 1.5 0 0 1 13 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-9"
    "A.5.5 0 0 1 2 14.5v-13zM3 2v12h8.5a.5.5 0 0 0 .5-.5v-11a.5.5 0 0 0-.5-.5H3z"
    "M4.5 4h6v1h-6V4zm0 2.5h6v1h-6v-1zm0 2.5h4v1h-4V9z"
)
_IC_COMPARE = (
    "M1.5 1h5a.5.5 0 0 1 .5.5v13a.5.5 0 0 1-.5.5h-5a.5.5 0 0 1-.5-.5v-13A.5.5 0 0 1 1.5 1z"
    "M2 2v12h4V2H2z"
    "M9.5 1h5a.5.5 0 0 1 .5.5v13a.5.5 0 0 1-.5.5h-5a.5.5 0 0 1-.5-.5v-13A.5.5 0 0 1 9.5 1z"
    "M10 2v12h4V2h-4z"
)
_IC_EXPORT_CSV = ("M2 1h12a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1zm0 1v12h12V2H2zm2 2h8v1H4V4zm0 2h8v1H4V6zm0 2h5v1H4V8z")
_IC_TICK_DIST = ("M1.5 12.5h2.5V8H1.5v4.5zm3.5 0H7.5V5H5v7.5zm3.5 0h2.5V2H8.5v10.5zm3.5 0H14v-5h-2.5v5.5z")
_IC_THEME_DARK = ("M8 1.2a.5.5 0 0 1 .47.66A5.8 5.8 0 1 0 14.14 9a.5.5 0 0 1 .66.47"
                  "A6.8 6.8 0 1 1 8 1.2z")
_IC_THEME_LIGHT = ("M8 1.5a.5.5 0 0 1 .5.5V3a.5.5 0 0 1-1 0V2a.5.5 0 0 1 .5-.5z"
                   "M8 13a.5.5 0 0 1 .5.5V14a.5.5 0 0 1-1 0v-.5A.5.5 0 0 1 8 13z"
                   "M14.5 7.5a.5.5 0 0 1 0 1H14a.5.5 0 0 1 0-1h.5z"
                   "M2.5 7.5a.5.5 0 0 1 0 1H2a.5.5 0 0 1 0-1h.5z"
                   "M12.6 3.4a.5.5 0 0 1 .7 0l.35.35a.5.5 0 1 1-.7.7l-.35-.35a.5.5 0 0 1 0-.7z"
                   "M2.35 13.65a.5.5 0 0 1 .7 0l.35.35a.5.5 0 0 1-.7.7l-.35-.35a.5.5 0 0 1 0-.7z"
                   "M12.95 12.95a.5.5 0 0 1 .7 0l.35.35a.5.5 0 0 1-.7.7l-.35-.35a.5.5 0 0 1 0-.7z"
                   "M2.7 2.7a.5.5 0 0 1 .7 0l.35.35a.5.5 0 1 1-.7.7L2.7 3.4a.5.5 0 0 1 0-.7z"
                   "M8 4a4 4 0 1 1 0 8 4 4 0 0 1 0-8z")
_IC_SETTINGS = ("M9.405 1.05c-.413-1.4-2.397-1.4-2.81 0l-.1.34a1.464 1.464 0 0 1-2.105.872l-.31-.17"
                "c-1.283-.698-2.686.705-1.987 1.987l.169.311c.446.82.023 1.841-.872 2.105l-.34.1"
                "c-1.4.413-1.4 2.397 0 2.81l.34.1a1.464 1.464 0 0 1 .872 2.105l-.17.31"
                "c-.698 1.283.705 2.686 1.987 1.987l.311-.169a1.464 1.464 0 0 1 2.105.872l.1.34"
                "c.413 1.4 2.397 1.4 2.81 0l.1-.34a1.464 1.464 0 0 1 2.105-.872l.31.17"
                "c1.283.698 2.686-.705 1.987-1.987l-.169-.311a1.464 1.464 0 0 1 .872-2.105l.34-.1"
                "c1.4-.413 1.4-2.397 0-2.81l-.34-.1a1.464 1.464 0 0 1-.872-2.105l.17-.31"
                "c.698-1.283-.705-2.686-1.987-1.987l-.311.169a1.464 1.464 0 0 1-2.105-.872l-.1-.34z"
                "M8 10.93a2.929 2.929 0 1 1 0-5.86 2.929 2.929 0 0 1 0 5.858z")
_IC_HELP = (
    "M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 13A6 6 0 1 1 8 2a6 6 0 0 1 0 12z"
    "m0-3.1a.75.75 0 1 0 0 1.5.75.75 0 0 0 0-1.5zM8.2 4.2c-1.2 0-2 .8-2.1 1.9h1"
    "c.1-.6.5-1 1.1-1 .7 0 1.1.4 1.1 1 0 .4-.2.7-.8 1.1-.8.5-1.3 1-1.3 2v.3h1"
    "v-.2c0-.6.3-.9.9-1.3.7-.5 1.2-1 1.2-1.9 0-1.1-.9-1.9-2.1-1.9z"
)
# Demo bar glyphs: keep in sync with web/src/utils/toolbarIcons.js.
_IC_DEMO_PREV = (
    "M11.354 1.646a.5.5 0 0 1 0 .708L5.707 8l5.647 5.646a.5.5 0 0 1-.708.708"
    "l-6-6a.5.5 0 0 1 0-.708l6-6a.5.5 0 0 1 .708 0z"
)
_IC_DEMO_PAUSE = (
    "M4.5 2a1 1 0 0 1 1 1v10a1 1 0 0 1-2 0V3a1 1 0 0 1 1-1zm6 0a1 1 0 0 1 1 1"
    "v10a1 1 0 0 1-2 0V3a1 1 0 0 1 1-1z"
)
_IC_DEMO_PLAY = (
    "M4.5 2.5a.5.5 0 0 1 .78-.42l8 5.5a.5.5 0 0 1 0 .84l-8 5.5A.5.5 0 0 1 4.5 13.5v-11z"
)
_IC_DEMO_NEXT = (
    "M4.646 1.646a.5.5 0 0 1 .708 0l6 6a.5.5 0 0 1 0 .708l-6 6a.5.5 0 0 1-.708-.708"
    "L10.293 8 4.646 2.354a.5.5 0 0 1 0-.708z"
)

# App icon - multi-colour 72x72 SVG rendered in the About dialog header.
# Timeline lanes + amber cursor + AI insight badge (keep in sync with
# images/btfviewer-ai-icon.svg and web htmlReport / index.html favicon).
_APP_VERSION = "1.0.2"
_APP_ICON_SVG = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72" viewBox="0 0 72 72">'
    '<rect width="72" height="72" rx="14" fill="#1C3A6E"/>'
    '<rect x="10" y="16" width="30" height="7" rx="3.5" fill="#5B9BD5"/>'
    '<rect x="16" y="27" width="24" height="7" rx="3.5" fill="#7EC8E3"/>'
    '<rect x="10" y="38" width="37" height="7" rx="3.5" fill="#5B9BD5"/>'
    '<rect x="20" y="49" width="20" height="7" rx="3.5" fill="#7EC8E3"/>'
    '<rect x="47" y="12" width="2.5" height="48" fill="#FFC107"/>'
    '<polygon points="43,12 54,12 48.5,19" fill="#FFC107"/>'
    '<circle cx="53" cy="48" r="8" fill="#12263f"/>'
    '<circle cx="53" cy="48" r="8" fill="none" stroke="#FFC107" stroke-width="1.5"/>'
    '<circle cx="53" cy="45" r="1.4" fill="#FFC107"/>'
    '<circle cx="50" cy="51" r="1.4" fill="#7EC8E3"/>'
    '<circle cx="56" cy="51" r="1.4" fill="#5B9BD5"/>'
    '<path d="M53 45 L50 51 L56 51 Z" fill="none" stroke="#FFC107" '
    'stroke-width="1" stroke-linejoin="round"/>'
    '</svg>'
)

_APP_DIR = os.path.dirname(os.path.abspath(__file__))
# User-supplied icons next to btf_viewer.py (or via btf_viewer.rc / BTF_VIEWER_ICON).
# When none are present, _APP_ICON_SVG is rasterised in-process (no external file).
_APP_ICON_CANDIDATES = (
    os.path.join(_APP_DIR, "app_icon.icns"),
    os.path.join(_APP_DIR, "app_icon.ico"),
    os.path.join(_APP_DIR, "app_icon.png"),
    os.path.join(os.path.dirname(_APP_DIR), "images", "app_icon.png"),
)
_APP_ICON_SIZES = (16, 24, 32, 48, 64, 128, 256)
_APP_ICON_CACHE: Optional["QIcon"] = None

def _icon_add_pixmap(icon: QIcon, pm: QPixmap) -> None:
    """Register one pixmap for all standard QIcon modes."""
    if pm.isNull():
        return
    for mode in (QIcon.Mode.Normal, QIcon.Mode.Active, QIcon.Mode.Selected):
        icon.addPixmap(pm, mode, QIcon.State.Off)

def _resolve_app_icon_path() -> Optional[str]:
    """Return path to a user/bundled app icon, or None for the built-in SVG."""
    env = os.environ.get("BTF_VIEWER_ICON", "").strip()
    if env:
        env = os.path.expanduser(env)
        if os.path.isfile(env):
            return env
    rc_path = os.path.join(_APP_DIR, "btf_viewer.rc")
    if os.path.isfile(rc_path):
        # _RcSettings repairs a damaged file, but only after this.
        cfg = configparser.ConfigParser(interpolation=None)
        try:
            cfg.read(rc_path, encoding="utf-8-sig")
            custom = cfg.get("app", "icon_path", fallback="").strip()
        except (OSError, UnicodeDecodeError, configparser.Error):
            custom = ""
        if custom:
            custom = os.path.expanduser(custom)
            if not os.path.isabs(custom):
                custom = os.path.normpath(os.path.join(_APP_DIR, custom))
            if os.path.isfile(custom):
                return custom
    for path in _APP_ICON_CANDIDATES:
        if os.path.isfile(path):
            return path
    return None

def _icon_from_native_file(path: str) -> Optional[QIcon]:
    """Load a multi-resolution .ico / .icns (Windows / macOS)."""
    if not path.lower().endswith((".ico", ".icns")):
        return None
    icon = QIcon(path)
    return icon if not icon.isNull() else None

def _pixmap_from_app_svg(size: int) -> QPixmap:
    pm, _ = rasterize_svg_pixmap(_APP_ICON_SVG, dest_w=size, dest_h=size)
    return pm

def _pixmap_from_embedded_app_icon(size: int) -> QPixmap:
    """Rasterise the built-in app icon without any external file."""
    if sys.platform != "win32":
        pm = _pixmap_from_app_svg(size)
        if not pm.isNull():
            return pm
    # Windows often lacks the Qt SVG plugin; QPainter path is always available.
    # Paint on QImage: QPainter(QPixmap) flashes a dummy HWND on Windows.
    img = QImage(size, size, QImage.Format.Format_ARGB32_Premultiplied)
    img.fill(Qt.GlobalColor.transparent)
    p = QPainter(img)
    p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    s = size / 72.0

    def _rr(x: float, y: float, w: float, h: float, r: float, color: str) -> None:
        p.setBrush(QBrush(QColor(color)))
        p.setPen(Qt.PenStyle.NoPen)
        p.drawRoundedRect(QRectF(x * s, y * s, w * s, h * s), r * s, r * s)

    _rr(0, 0, 72, 72, 14, "#1C3A6E")
    _rr(10, 16, 30, 7, 3.5, "#5B9BD5")
    _rr(16, 27, 24, 7, 3.5, "#7EC8E3")
    _rr(10, 38, 37, 7, 3.5, "#5B9BD5")
    _rr(20, 49, 20, 7, 3.5, "#7EC8E3")
    _rr(47, 12, 2.5, 48, 0, "#FFC107")
    p.setBrush(QBrush(QColor("#FFC107")))
    p.setPen(Qt.PenStyle.NoPen)
    p.drawPolygon(QPolygonF([
        QPointF(43 * s, 12 * s),
        QPointF(54 * s, 12 * s),
        QPointF(48.5 * s, 19 * s),
    ]))
    # AI insight badge at the cursor
    cx, cy, rad = 53.0 * s, 48.0 * s, 8.0 * s
    p.setBrush(QBrush(QColor("#12263f")))
    p.drawEllipse(QPointF(cx, cy), rad, rad)
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.setPen(QPen(QColor("#FFC107"), max(1.0, 1.5 * s)))
    p.drawEllipse(QPointF(cx, cy), rad, rad)
    p.setPen(Qt.PenStyle.NoPen)
    for dx, dy, color in (
        (0.0, -3.0, "#FFC107"),
        (-3.0, 3.0, "#7EC8E3"),
        (3.0, 3.0, "#5B9BD5"),
    ):
        p.setBrush(QBrush(QColor(color)))
        p.drawEllipse(QPointF(cx + dx * s, cy + dy * s), 1.4 * s, 1.4 * s)
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.setPen(QPen(QColor("#FFC107"), max(1.0, 1.0 * s)))
    p.drawPolygon(QPolygonF([
        QPointF(cx, cy - 3 * s),
        QPointF(cx - 3 * s, cy + 3 * s),
        QPointF(cx + 3 * s, cy + 3 * s),
    ]))
    p.end()
    return QPixmap.fromImage(img)

def _embedded_app_icon() -> QIcon:
    """Default icon compiled into the app (vector fallback, no external file)."""
    icon = QIcon()
    for sz in _APP_ICON_SIZES:
        _icon_add_pixmap(icon, _pixmap_from_embedded_app_icon(sz))
    return icon

def _build_app_icon(icon_path: Optional[str] = None) -> QIcon:
    """Build a multi-resolution QIcon for window title bar and OS taskbar/dock."""
    path = icon_path if icon_path is not None else _resolve_app_icon_path()
    if path and os.path.isfile(path):
        native = _icon_from_native_file(path)
        if native is not None:
            return native
        icon = QIcon()
        if path.lower().endswith(".svg"):
            with open(path, encoding="utf-8") as fh:
                svg_data = fh.read()
            for sz in _APP_ICON_SIZES:
                pm, _ = rasterize_svg_pixmap(svg_data, dest_w=sz, dest_h=sz)
                if not pm.isNull():
                    _icon_add_pixmap(icon, pm)
            if not icon.isNull():
                return icon
        else:
            source = QPixmap(path)
            if not source.isNull():
                for sz in _APP_ICON_SIZES:
                    _icon_add_pixmap(icon, source.scaled(
                        sz, sz,
                        Qt.AspectRatioMode.KeepAspectRatio,
                        Qt.TransformationMode.SmoothTransformation,
                    ))
                if not icon.isNull():
                    return icon
    return _embedded_app_icon()

def app_icon() -> QIcon:
    """Cached application icon (taskbar / dock / window chrome)."""
    global _APP_ICON_CACHE
    if _APP_ICON_CACHE is None:
        _APP_ICON_CACHE = _build_app_icon()
    return _APP_ICON_CACHE

def _core_color(core_name: str) -> str:
    """Return a distinct color hex string for a core name like 'Core_N'."""
    if _RENDER_RUNTIME.colorblind_active:
        palette = _PALETTE_COLORBLIND_DARK if _RENDER_RUNTIME.is_dark else _PALETTE_COLORBLIND
    else:
        palette = _CORE_PALETTE
    if core_name.startswith("Core_"):
        tail = core_name[5:]
        if tail.isdigit():
            return palette[int(tail) % len(palette)]
    return "#AAAAAA"

# Alpha-tint overlaid on task colours to indicate which core a segment ran on.
_CORE_TINTS = {
    "Core_0": QColor(255, 255, 255, 0),   # no tint
    "Core_1": QColor(0,   0,   40,  40),  # subtle blue
    "Core_2": QColor(0,   40,  0,   40),  # subtle green
    "Core_3": QColor(40,  0,   0,   40),  # subtle red
    "Core_?": QColor(60,  60,  60,  60),  # grey for unknown cores
}

# Colour overrides for specific well-known task names.
_SPECIAL_COLORS: Dict[str, QColor] = {
    "TICK": QColor("#E8C84A"),
}

# ---- STI event colours ----------------------------------------------------
# Fixed colours for well-known STI notes; unknown notes get auto-assigned
# colours from the internal _STI_PALETTE (defined in Timeline Widget below).
_STI_COLORS: Dict[str, QColor] = {
    "take_mutex":   QColor("#E05050"),
    "give_mutex":   QColor("#50C050"),
    "create_mutex": QColor("#5080E0"),
    "trigger":      QColor("#C08030"),
    # Unknown notes are assigned dynamically by _sti_color().
}

