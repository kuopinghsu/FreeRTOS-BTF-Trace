"""The colours, shapes and control styles of the desktop app.

In step with the Rust app (``BTFViewer-Rust/crates/btf-viewer/src/theme.rs``,
``DARK`` and ``LIGHT``). The web app has its own table in
``web/src/utils/uiTheme.js``. Trace-data colors stay elsewhere.
"""
from __future__ import annotations

from typing import Dict

# ``workspace`` is the window, ``bar`` the toolbar, rails and status bar,
# ``view`` lists, tables and text fields, ``surface`` menus, tooltips and
# cards, ``control`` buttons. ``divider`` separates areas and frames cards,
# ``control_border`` outlines buttons and fields.
UI_THEME: Dict[str, Dict[str, object]] = {
    "dark": {
        "workspace": "#1E1F23",
        "bar": "#17181B",
        "view": "#17181B",
        "view_alt": "#1C1D21",
        "surface": "#26272C",
        "control": "#2B2D32",
        "hover": "#35373E",
        "pressed": "#40434B",
        "selected": "#233A5E",
        "accent": "#6EA8FE",
        "on_accent": "#0B1526",
        "accent_ui": "#86B7FF",
        "focus": "#6EA8FE",
        "fg": "#E4E6EA",
        "fg_dim": "#9FA6B2",
        "disabled": "#636874",
        "divider": "#33353B",
        "control_border": "#474A52",
        "success": "#4CC38A",
        "warning": "#E8B04B",
        "destructive": "#F2706A",
        "tl_ruler": "#1B1C20",
        "tl_labels": "#1B1C20",
        "tl_row": "#1F2025",
        "tl_row_alt": "#25262B",
        "tl_grid": "#2E3036",
        "tl_text": "#D6D9DF",
        "tl_sti": "#1B1E2B",
        "tl_core": "#272A3A",
        "ctrl_h": 30,
        "radius_ctrl": 7,
        "radius_card": 10,
        "sp_1": 4,
        "sp_2": 8,
        "sp_3": 12,
        "sp_4": 16,
    },
    "light": {
        "workspace": "#F8F9FB",
        "bar": "#EFF1F4",
        "view": "#FFFFFF",
        "view_alt": "#F5F6F8",
        "surface": "#FFFFFF",
        "control": "#FFFFFF",
        "hover": "#E8EBEF",
        "pressed": "#DADEE5",
        "selected": "#DCE8FE",
        "accent": "#2563EB",
        "on_accent": "#FFFFFF",
        "accent_ui": "#1D57D6",
        "focus": "#2563EB",
        "fg": "#1D2128",
        "fg_dim": "#5B6472",
        "disabled": "#A3A9B4",
        "divider": "#E0E3E8",
        "control_border": "#C6CBD3",
        "success": "#1B7F49",
        "warning": "#95600F",
        "destructive": "#CF3434",
        "tl_ruler": "#F1F3F6",
        "tl_labels": "#F8F9FB",
        "tl_row": "#FFFFFF",
        "tl_row_alt": "#F6F7F9",
        "tl_grid": "#E4E7EC",
        "tl_text": "#2B313B",
        "tl_sti": "#F0F5FB",
        "tl_core": "#E6EDF8",
        "ctrl_h": 30,
        "radius_ctrl": 7,
        "radius_card": 10,
        "sp_1": 4,
        "sp_2": 8,
        "sp_3": 12,
        "sp_4": 16,
    },
}


def mix_hex(a: str, b: str, t: float) -> str:
    """The color *t* of the way from *a* to *b* (both ``#RRGGBB``)."""
    ca, cb = (tuple(int(c.lstrip("#")[i:i + 2], 16) for i in (0, 2, 4)) for c in (a, b))
    return "#" + "".join(f"{int(x + (y - x) * t + 0.5):02X}" for x, y in zip(ca, cb))


def readable_on(bg: str, ink: str, least: float) -> str:
    """*ink*, or the nearest color to it that has the contrast *least* on *bg*."""
    if contrast_ratio(ink, bg) >= least:
        return ink
    pole = "#000000" if contrast_ratio("#000000", bg) >= contrast_ratio("#FFFFFF", bg) else "#FFFFFF"
    for k in range(1, 17):
        c = mix_hex(ink, pole, k / 16)
        if contrast_ratio(c, bg) >= least:
            return c
    return pole


def timeline_tokens(is_dark: bool) -> Dict[str, str]:
    """The colors of the timeline and the CPU load graph (Rust: ``Tokens::c_*``)."""
    p = {k: str(v) for k, v in ui_theme_tokens(is_dark).items() if isinstance(v, str)}
    text, dim, link, core = p["tl_text"], p["fg_dim"], p["accent_ui"], p["tl_core"]
    return dict(
        ruler_bg=p["tl_ruler"],
        label_bg=p["tl_labels"],
        row_even=p["tl_row"],
        row_odd=p["tl_row_alt"],
        sep=p["tl_grid"],
        grid=mix_hex(p["tl_row"], p["fg"], 0.2 if is_dark else 0.18),
        tick=p["disabled"],
        label_txt=text,
        sti_bg=p["tl_sti"],
        sti_lbl=readable_on(p["tl_labels"], mix_hex(text, link, 0.4), 4.5),
        corner_bg=p["tl_ruler"],
        header_txt=readable_on(p["tl_ruler"], dim, 4.0),
        core_sum_bg=core,
        core_sep=mix_hex(core, text, 0.16),
        core_hdr_bg=core,
        core_arrow=readable_on(core, mix_hex(dim, link, 0.5), 3.0),
        core_lbl=readable_on(core, text, 4.5),
        core_sub_even=mix_hex(p["tl_row"], core, 0.3),
        core_sub_odd=mix_hex(p["tl_row_alt"], core, 0.3),
        core_sub_sep=p["tl_grid"],
        core_sub_lbl=readable_on(p["tl_labels"], mix_hex(text, dim, 0.4), 4.5),
        load_grid=mix_hex(p["tl_row"], p["fg"], 0.14),
        load_pct=readable_on(p["tl_labels"], p["success"], 4.5),
        hover=p["hover"],
        selected=p["selected"],
    )


def skin_tokens(is_dark: bool) -> Dict[str, object]:
    """:data:`UI_THEME` and the colors that follow from it, for stylesheets.

    The names of the older shell table (``win_bg``, ``mid``, ``tb_hover`` …)
    are kept beside the roles above.
    """
    t = ui_theme_tokens(is_dark)
    c = {k: str(v) for k, v in t.items() if isinstance(v, str)}
    win, fg, dim, accent = c["workspace"], c["fg"], c["fg_dim"], c["accent"]
    t.update(
        win_bg=win,
        win_base=c["view"],
        mid=c["bar"],
        text=fg,
        input_fg=fg,
        muted_text=dim,
        sub_text=dim,
        status_text=dim,
        accent_hover=mix_hex(accent, "#FFFFFF" if is_dark else "#000000", 0.14),
        on_selected=fg,
        menu_bg=c["surface"],
        sep=c["divider"],
        tb_hover=c["hover"],
        tb_pressed=c["pressed"],
        tb_checked_bg=c["selected"],
        tb_checked_fg=c["accent_ui"],
        tb_disabled=c["disabled"],
        list_hover=c["hover"],
        cb_border=c["control_border"],
        cb_bg=c["view"],
        input_bg=c["view"],
        input_border=c["control_border"],
        input_hover=mix_hex(c["control_border"], fg, 0.2),
        combo_bg=c["view"],
        combo_view_bg=c["surface"],
        disabled_bg=mix_hex(win, c["control"], 0.5),
        tooltip_bg=c["surface"],
        tooltip_fg=fg,
        tooltip_border=c["control_border"],
        icon_tint=mix_hex(dim, fg, 0.45),
        sb_bg=win,
        sb_handle=mix_hex(win, fg, 0.26),
        sb_handle_hov=mix_hex(win, fg, 0.45),
        scroll_bg=win,
        track=mix_hex(win, fg, 0.09 if is_dark else 0.07),
        segment=mix_hex(win, fg, 0.22) if is_dark else c["view"],
        selection_bg=mix_hex(c["view"], accent, 0.4),
        sem_ok=c["success"],
        sem_warn=c["warning"],
        sem_err=c["destructive"],
    )
    return t


def wash(is_dark: bool, color: str) -> str:
    """A light wash of *color* over the window, for chips and notes."""
    return mix_hex(str(UI_THEME["dark" if is_dark else "light"]["workspace"]), color, 0.16 if is_dark else 0.1)


def wash_border(is_dark: bool, color: str) -> str:
    """The border that goes with :func:`wash`."""
    return mix_hex(str(UI_THEME["dark" if is_dark else "light"]["workspace"]), color, 0.42 if is_dark else 0.38)


BUTTON_ROLES = ("primary", "secondary", "quiet", "destructive")

REPORT_EXPAND_TABS = ("stats", "ai")
REPORT_EXPAND_FRACTION = 0.82
REPORT_EXPAND_MIN_TIMELINE = 240
REPORT_EXPAND_MIN_REPORT = 180

TEXT_CONTRAST_MIN = 4.5
UI_CONTRAST_MIN = 3.0


def ui_theme_tokens(is_dark: bool) -> Dict[str, object]:
    """Return a copy of the semantic token table for *is_dark*."""
    return dict(UI_THEME["dark" if is_dark else "light"])


def _relative_luminance(hex_color: str) -> float:
    h = hex_color.lstrip("#")
    chans = [int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)]
    lin = [c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4 for c in chans]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def contrast_ratio(a: str, b: str) -> float:
    """WCAG 2.x contrast ratio between two ``#RRGGBB`` colors."""
    la, lb = sorted((_relative_luminance(a), _relative_luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def report_expand_allowed(tab: str) -> bool:
    return tab in REPORT_EXPAND_TABS


def expanded_report_width(
    available_px: float,
    fraction: float = REPORT_EXPAND_FRACTION,
    min_report: int = REPORT_EXPAND_MIN_REPORT,
    current: int = 0,
) -> int:
    """Report width in expanded mode: ~82% of the workspace, but always leaving
    the timeline ``REPORT_EXPAND_MIN_TIMELINE`` px, never below the panel
    minimum, and never narrower than the report already is (*current*)."""
    avail = max(0, int(available_px or 0))
    wanted = min(int(avail * fraction), avail - REPORT_EXPAND_MIN_TIMELINE)
    return max(min_report, wanted, int(current or 0))


STATUS_CUES: Dict[str, str] = {"error": "✖", "warning": "⚠", "success": "✓", "info": ""}


def status_cue_text(msg: str, severity: str = "info") -> str:
    """Prefix a status line with a severity glyph so meaning never depends on
    color alone. Idempotent; info lines stay quiet."""
    text = str(msg or "")
    cue = STATUS_CUES.get(severity, "")
    if not text or not cue or text.startswith(cue):
        return text
    return f"{cue} {text}"


def report_expand_button(expanded: bool, return_pending: bool = False) -> Dict[str, str]:
    """Header button state for the report expand / restore / return cycle."""
    if expanded:
        return {"label": "Restore layout", "tooltip": "Restore the previous panel width"}
    if return_pending:
        return {"label": "Back to report", "tooltip": "Re-expand the report you were reading"}
    return {"label": "Expand report", "tooltip": "Give the report most of the workspace"}


def button_qss(role: str, tokens: Dict[str, object], *, object_name: str = "",
               height: int = 0) -> str:
    """QSS for a primary / secondary / quiet / destructive push button.

    *height* is that of the whole button; the usual one when 0.
    """
    if role not in BUTTON_ROLES:
        raise ValueError(f"unknown button role: {role}")
    sel = f"QPushButton#{object_name}" if object_name else "QPushButton"
    # Qt counts the border on top of ``min-height``.
    height = (height or int(tokens["ctrl_h"])) - 2
    c = {k: str(v) for k, v in tokens.items()}
    is_dark = _relative_luminance(c["workspace"]) < 0.2
    box = (f"border-radius:{int(tokens['radius_ctrl'])}px; min-height:{height}px;"
           f" padding:0 {int(tokens['sp_4']) - 2}px;")
    accent_hover = mix_hex(c["accent"], "#FFFFFF" if is_dark else "#000000", 0.14)
    off = (f"{sel}:disabled {{ background:{mix_hex(c['workspace'], c['control'], 0.5)};"
           f" color:{c['disabled']}; border-color:{c['divider']}; }}")
    focus = f"{sel}:focus {{ border:2px solid {c['focus']}; }}"
    if role == "primary":
        return (
            f"{sel} {{ background:{c['accent']}; color:{c['on_accent']};"
            f" border:1px solid {c['accent']}; font-weight:600; {box} }}"
            f"{sel}:hover, {sel}:pressed {{ background:{accent_hover}; border-color:{accent_hover}; }}"
            f"{sel}:focus {{ border:2px solid {mix_hex(c['accent'], c['fg'], 0.5)}; }}"
            + off
        )
    if role == "destructive":
        return (
            f"{sel} {{ background:transparent; color:{c['destructive']};"
            f" border:1px solid {c['destructive']}; {box} }}"
            f"{sel}:hover {{ background:{c['destructive']}; color:{c['on_accent']}; }}"
            + focus + off
        )
    if role == "quiet":
        return (
            f"{sel} {{ background:transparent; color:{c['fg']}; border:1px solid transparent; {box} }}"
            f"{sel}:hover {{ background:{c['hover']}; }}"
            f"{sel}:pressed {{ background:{c['pressed']}; }}"
            + focus
            + f"{sel}:disabled {{ color:{c['disabled']}; }}"
        )
    return (
        f"{sel} {{ background:{c['control']}; color:{c['fg']};"
        f" border:1px solid {c['control_border']}; {box} }}"
        f"{sel}:hover {{ background:{c['hover']}; }}"
        f"{sel}:pressed {{ background:{c['pressed']}; }}"
        + focus + off
    )
