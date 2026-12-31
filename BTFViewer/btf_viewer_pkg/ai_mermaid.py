"""Render a mermaid sequence/flowchart subset to SVG (no JS engine).

Used by the Desktop AI pane (QTextBrowser) and HTML export. Web uses the same
layout rules in ``web/src/utils/aiMermaid.js`` so diagrams stay in sync.
"""
from __future__ import annotations

import base64
import html
import math
import re
from typing import Any, Dict, List, Optional, Sequence, Tuple

from .ai_tools import btf_highlight_href, btf_jump_href


def _svg_sans_family() -> str:
    """Qt SVG needs a real face; CSS ``sans-serif`` warns as ``Sans-serif``."""
    try:
        from .timeline_util import _get_sans_font_family
        return _get_sans_font_family()
    except Exception:
        return "Arial"

_PARTICIPANT_RE = re.compile(
    r"^(?:participant|actor)\s+(\S+)(?:\s+as\s+(.+))?$", re.IGNORECASE
)
# The sender is the shortest match, so the arrow of ``H-->>L`` keeps its dashes;
# ``+`` / ``-`` before the receiver (activation marks) are not part of its name.
_ARROW_RE = re.compile(
    r"^(\S+?)\s*(-->>|->>|->|--x|-x|-->)\s*[+-]?([^\s+\->:]\S*)\s*:\s*(.*)$"
)
_NOTE_RE = re.compile(
    r"^Note\s+(?:over|left of|right of)\s+([^:]+):\s*(.*)$", re.IGNORECASE
)
# A flowchart line is ``node (link node)*``. A label may be quoted
# (``A["SM[46]"]``) and a square one may hold a task id (``A[SM[46]]``).
# Two-character brackets (``((circle))``, ``([stadium])``, ``[(database)]``) are
# tried first, and a class (``:::hot``) may follow any of them.
_NODE_RE = re.compile(
    r"([A-Za-z0-9_]+)\s*(?:"
    r'\({2,3}("[^"]*"|(?:[^()]|\([^()]*\))+)\){2,3}'
    r'|\(\[("[^"]*"|(?:[^\[\]]|\[[^\[\]]*\])+)\]\)'
    r'|\[\(("[^"]*"|(?:[^()]|\([^()]*\))+)\)\]'
    r'|\[("[^"]*"|(?:[^\[\]]|\[[^\[\]]*\])+|[^\]]+)\]'
    r'|\(("[^"]*"|[^\)]+)\)'
    r'|\{\{("[^"]*"|[^}]+)\}\}'
    r'|\{("[^"]*"|[^}]+)\})?\s*'
    r"(?::::[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*\s*)?"
)
_FLOW_AND_RE = re.compile(r"&\s*")
# Supports A --> B, A -->|lab| B, and A -- lab --> B (models often emit the last).
_LINK_RE = re.compile(
    r"(?:(?:-->|-\.->|==>|---)(?:\s*\|([^|]+)\|)?|--\s+(.+?)\s+-->)\s*"
)
# A line with a link, whether or not ``_flow_line`` can read it.
_FLOW_ARROW_RE = re.compile(r"[^\s-].*?(?:-->|\.->|==>|---|--[xo]\s|~~~)")
_FLOW_KEYWORD_RE = re.compile(
    r"(?:subgraph|style|classdef|class|linkstyle|click|direction)\s", re.IGNORECASE
)
_BREAK_RE = re.compile(r"<br\s*/?>", re.IGNORECASE)
_JUMP_RE = re.compile(r"jump:([0-9]+(?:\.[0-9]+)?)")
# Graph node ids (F, E0, C3, H1, S0) — not timeline targets.
_GRAPH_NODE_ID_RE = re.compile(r"^[A-Za-z]\d{0,3}$")
# Unique names: the Desktop bundle flattens modules; a shared ``_TASK_ID_RE``
# from ai_tools (with a capture group) must not be overwritten by this pattern.
_MERMAID_TASK_ID_RE = re.compile(r"\[[0-9]+\]|\[[0-9a-fA-FxX]+\]")
_CORE_LABEL_RE = re.compile(r"^Core[_\s]?\d+$", re.IGNORECASE)
_MERMAID_TASK_TOKEN_RE = re.compile(r"^[A-Za-z][A-Za-z0-9_.\-]{0,47}$")


def actionable_diagram_highlight(label: str) -> Optional[str]:
    """Return a highlight target when *label* can resolve to a task or core.

    Evidence-graph / investigation-tree nodes are prose findings and
    hypotheses; listing them under the figure is noise. Keep task ids
    (``Low[266]``), core names (``Core_0``), and short tokens (``CS20``).
    """
    text = _JUMP_RE.sub("", str(label or "")).strip()
    text = re.sub(r"\s+", " ", text).strip(" ·,-")
    if not text or _GRAPH_NODE_ID_RE.fullmatch(text):
        return None
    if _MERMAID_TASK_ID_RE.search(text):
        return text
    if _CORE_LABEL_RE.fullmatch(text):
        return text
    if " " in text or len(text) > 48:
        return None
    if _MERMAID_TASK_TOKEN_RE.fullmatch(text):
        return text
    return None


def _note_box_w(note: str) -> float:
    return float(min(200, 16 + 6 * min(len(note or ""), 36)))


def mermaid_palette(is_dark: bool = True) -> Dict[str, str]:
    """SVG fills/strokes for evidence-graph and investigation-tree diagrams."""
    if is_dark:
        return {
            "bg": "#12161d",
            "lane": "#3a4658",
            "node_fill": "#1e3348",
            "node_stroke": "#5b9bd5",
            "node_text": "#dbe2ea",
            "edge": "#5b9bd5",
            "edge_label": "#c5d0dc",
            "arrow": "#6fbf9a",
            "msg": "#a8b4c4",
            "note_fill": "#2a2418",
            "note_stroke": "#c9a227",
            "note_text": "#e6d48a",
        }
    return {
        "bg": "#F7F9FC",
        "lane": "#C0C8D4",
        "node_fill": "#E8F1FA",
        "node_stroke": "#0066CC",
        "node_text": "#1E1E1E",
        "edge": "#0066CC",
        "edge_label": "#333333",
        "arrow": "#166534",
        "msg": "#444444",
        "note_fill": "#FFF8E6",
        "note_stroke": "#9a4d00",
        "note_text": "#5c3d00",
    }


def _svg_arrowhead(x1: float, y1: float, x2: float, y2: float, color: str, size: float = 8.0) -> str:
    """Triangle at (x2,y2); Qt paints ``<marker>`` as a stray blob at the origin."""
    dx, dy = x2 - x1, y2 - y1
    length = math.hypot(dx, dy) or 1.0
    ux, uy = dx / length, dy / length
    tip_x, tip_y = x2, y2
    bx, by = tip_x - ux * size, tip_y - uy * size
    px, py = -uy * size * 0.45, ux * size * 0.45
    return (
        f'<polygon points="{tip_x:.1f},{tip_y:.1f} {bx + px:.1f},{by + py:.1f} '
        f'{bx - px:.1f},{by - py:.1f}" fill="{color}"/>'
    )


def _plain_label(text: Optional[str]) -> str:
    """A label without its quotes and line-break tags."""
    s = (text or "").strip()
    if len(s) >= 2 and s[0] == s[-1] == '"':
        s = s[1:-1]
    return _BREAK_RE.sub(" ", s).strip()


def _flow_line(
    line: str,
) -> Tuple[List[Tuple[str, str]], List[Tuple[str, str, str]]]:
    """``(nodes, edges)`` of one flowchart line: ``(id, label)`` pairs and
    ``(from, to, label)`` triples. Two empty lists when it is neither."""
    nodes: List[Tuple[str, str]] = []
    edges: List[Tuple[str, str, str]] = []
    # ``A & B --> C & D`` links every node of one group to every node of the next.
    before: List[str] = []
    group: List[str] = []
    link = ""
    pos = 0
    while True:
        nm = _NODE_RE.match(line, pos)
        if not nm:
            return [], []
        label = next((g for g in nm.groups()[1:] if g), "")
        nodes.append((nm.group(1), _plain_label(label)))
        group.append(nm.group(1))
        pos = nm.end()
        also = _FLOW_AND_RE.match(line, pos)
        if also:
            pos = also.end()
            continue
        edges.extend((a, b, link) for a in before for b in group)
        if pos >= len(line):
            break
        lm = _LINK_RE.match(line, pos)
        if not lm:
            return [], []
        link = _plain_label(lm.group(1) or lm.group(2))
        before, group = group, []
        pos = lm.end()
    if not edges and nodes[0] == ("end", ""):
        return [], []  # closes a subgraph
    return nodes, edges


def extract_mermaid_fences(text: str) -> List[str]:
    """Return mermaid code bodies from fenced blocks."""
    out: List[str] = []
    lines = (text or "").replace("\r\n", "\n").split("\n")
    i = 0
    while i < len(lines):
        stripped = lines[i].strip()
        if stripped.startswith("```"):
            lang = stripped[3:].strip().lower()
            i += 1
            body: List[str] = []
            while i < len(lines) and not lines[i].strip().startswith("```"):
                body.append(lines[i])
                i += 1
            if i < len(lines):
                i += 1
            if lang == "mermaid":
                out.append("\n".join(body).strip())
            continue
        i += 1
    return out


def mermaid_link_targets(source: str) -> List[Tuple[str, str]]:
    """``(kind, value)`` pairs: jump times and actionable highlight labels."""
    found: List[Tuple[str, str]] = []
    seen = set()

    def _add_hl(label: str) -> None:
        target = actionable_diagram_highlight(label)
        if not target or ("highlight", target) in seen:
            return
        seen.add(("highlight", target))
        found.append(("highlight", target))

    for m in _JUMP_RE.finditer(source or ""):
        key = ("jump", m.group(1))
        if key not in seen:
            seen.add(key)
            found.append(key)
    for line in (source or "").splitlines():
        s = line.strip().rstrip(";")
        low = s.lower()
        if not s or low.startswith(("graph ", "flowchart ", "sequencediagram", "%%")):
            continue
        pm = _PARTICIPANT_RE.match(s)
        if pm:
            _add_hl(_plain_label(pm.group(2)) or pm.group(1) or "")
            continue
        # Prefer display labels; bare ids (F, C0) are not timeline targets.
        for _nid, label in _flow_line(s)[0]:
            _add_hl(label)
    return found


def mermaid_hit_regions(source: str) -> List[Dict[str, Any]]:
    """Clickable node boxes in SVG user units: ``x,y,w,h,kind,value``."""
    text = (source or "").strip()
    if not text:
        return []
    first = ""
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith("%%"):
            first = s.lower()
            break
    if first.startswith("sequencediagram"):
        return _sequence_hits(text)
    if first.startswith("graph ") or first.startswith("flowchart "):
        return _flowchart_hits(text)
    return []


def mermaid_node_action(label: str) -> Tuple[str, str]:
    """Click action for a diagram node: ``jump`` if the label has jump:TIME."""
    text = str(label or "").strip()
    m = _JUMP_RE.search(text)
    if m:
        return "jump", m.group(1)
    return "highlight", text


def _node_href_attr(label: str) -> str:
    kind, value = mermaid_node_action(label)
    if kind == "jump":
        return f' href="{html.escape(btf_jump_href(value), quote=True)}"'
    return f' href="{html.escape(btf_highlight_href(value), quote=True)}"'


def hit_test_mermaid(
    source: str,
    local_x: float,
    local_y: float,
    *,
    scale: float = 1.0,
) -> Optional[Tuple[str, str]]:
    """Return ``(kind, value)`` if ``(local_x, local_y)`` hits a node."""
    sx = float(scale) if scale else 1.0
    if sx <= 0:
        sx = 1.0
    px, py = float(local_x), float(local_y)
    for hit in mermaid_hit_regions(source):
        x = float(hit["x"]) * sx
        y = float(hit["y"]) * sx
        w = float(hit["w"]) * sx
        h = float(hit["h"]) * sx
        if x <= px <= x + w and y <= py <= y + h:
            return str(hit["kind"]), str(hit["value"])
    return None


def _svg_to_png_bytes(svg: str, fill: str = "#12161d") -> Optional[Tuple[bytes, int, int]]:
    """Rasterize SVG for QTextBrowser (avoids Qt's oversized SVG buffer warning)."""
    try:
        from ._imports import QBuffer, QByteArray, QColor, QIODevice
        from .config import rasterize_svg_image
    except Exception:
        return None
    img, _ = rasterize_svg_image(svg, fill=QColor(fill or "#12161d"))
    if img.isNull():
        return None
    ba = QByteArray()
    buf = QBuffer(ba)
    if not buf.open(QIODevice.OpenModeFlag.WriteOnly):
        return None
    if not img.save(buf, "PNG"):
        return None
    return bytes(ba.data()), int(img.width()), int(img.height())


def mermaid_to_svg(source: str, *, interactive: bool = True, is_dark: bool = True) -> str:
    """Return an SVG string, or empty if the dialect is unsupported."""
    text = (source or "").strip()
    if not text:
        return ""
    first = ""
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith("%%"):
            first = s.lower()
            break
    if first.startswith("sequencediagram"):
        return _sequence_svg(text, interactive=interactive, is_dark=is_dark)
    if first.startswith("graph ") or first.startswith("flowchart "):
        return _flowchart_svg(text, interactive=interactive, is_dark=is_dark)
    return ""


def mermaid_zoom_token(source: str) -> str:
    """URL-safe token for ``btfmermaid:zoom/…`` (no extra colons)."""
    return base64.urlsafe_b64encode((source or "").encode("utf-8")).decode("ascii").rstrip("=")


def decode_mermaid_zoom_token(token: str) -> str:
    """Inverse of ``mermaid_zoom_token``; empty on bad input."""
    raw = str(token or "").strip()
    if not raw:
        return ""
    pad = "=" * ((4 - len(raw) % 4) % 4)
    try:
        return base64.urlsafe_b64decode(raw + pad).decode("utf-8")
    except (ValueError, TypeError):
        return ""


def mermaid_block_html(
    source: str, *, as_img: bool = True, zoomable: bool = True, is_dark: bool = True,
) -> str:
    """Wrap a mermaid source in HTML (img for QTextBrowser, inline SVG for export)."""
    svg = mermaid_to_svg(source, interactive=not as_img, is_dark=is_dark)
    if not svg:
        esc = html.escape(source)
        return f'<pre><code class="language-mermaid">{esc}</code></pre>'
    if as_img:
        png = _svg_to_png_bytes(svg, fill=mermaid_palette(is_dark)["bg"])
        if png:
            raw, iw, _ih = png
            b64 = base64.b64encode(raw).decode("ascii")
            fig = (
                # No height: Qt then keeps the shape of a picture wider than
                # the chat (its max-width narrows the width only).
                f'<img class="ai-mermaid-img" alt="mermaid diagram" '
                f'width="{iw}" '
                f'src="data:image/png;base64,{b64}">'
            )
        else:
            b64 = base64.b64encode(svg.encode("utf-8")).decode("ascii")
            wm = re.search(r'\bwidth="(\d+(?:\.\d+)?)"', svg)
            size_attr = f' width="{wm.group(1)}"' if wm else ""
            fig = (
                f'<img class="ai-mermaid-img" alt="mermaid diagram"{size_attr} '
                f'src="data:image/svg+xml;base64,{b64}">'
            )
    else:
        fig = f'<div class="ai-mermaid-svg">{svg}</div>'
    if zoomable:
        token = html.escape(mermaid_zoom_token(source), quote=True)
        fig = (
            f'<a href="btfmermaid:zoom/{token}" class="ai-mermaid-zoom" '
            f'title="Open larger view">{fig}</a>'
        )
    links = _link_row_html(source)
    return f'<div class="ai-mermaid">{fig}{links}</div>'


def _link_row_html(source: str) -> str:
    parts: List[str] = []
    for kind, value in mermaid_link_targets(source):
        esc = html.escape(value)
        if kind == "jump":
            parts.append(
                f'<a href="{html.escape(btf_jump_href(value), quote=True)}" '
                f'class="ai-jump">jump:{esc}</a>'
            )
        else:
            parts.append(
                f'<a href="{html.escape(btf_highlight_href(value), quote=True)}" '
                f'class="ai-hl">{esc}</a>'
            )
    if not parts:
        return ""
    return '<p class="ai-mermaid-links">' + " · ".join(parts) + "</p>"


def _svg_esc(text: str) -> str:
    return html.escape(text or "", quote=True)


def _parse_sequence(source: str) -> Tuple[List[Tuple[str, str]], Dict[str, int], List[Tuple[str, Any]]]:
    participants: List[Tuple[str, str]] = []
    index: Dict[str, int] = {}
    rows: List[Tuple[str, Any]] = []

    def _ensure(pid: str, label: Optional[str] = None) -> None:
        key = pid.strip()
        if not key:
            return
        if key not in index:
            index[key] = len(participants)
            participants.append((key, (label or key).strip() or key))
        elif label:
            i = index[key]
            participants[i] = (key, label.strip() or participants[i][1])

    for raw in source.splitlines():
        line = raw.strip()
        if not line or line.lower() == "sequencediagram" or line.lower() == "autonumber":
            continue
        if line.lower().startswith("title "):
            continue
        pm = _PARTICIPANT_RE.match(line)
        if pm:
            _ensure(pm.group(1), _plain_label(pm.group(2)))
            continue
        am = _ARROW_RE.match(line)
        if am:
            _ensure(am.group(1))
            _ensure(am.group(3))
            rows.append(("arrow", am.group(1), am.group(3), am.group(2), _plain_label(am.group(4))))
            continue
        nm = _NOTE_RE.match(line)
        if nm:
            who = nm.group(1).split(",")[0].strip()
            if not who:
                continue
            _ensure(who)
            rows.append(("note", who, _plain_label(nm.group(2))))
    return participants, index, rows


def _sequence_geom(source: str) -> Optional[Dict[str, Any]]:
    participants, index, rows = _parse_sequence(source)
    if not participants:
        return None
    box_w = 120.0
    col_w = 150.0
    top = 32.0
    row_h = 40.0
    half = box_w / 2.0
    for row in rows:
        if row[0] == "note":
            half = max(half, _note_box_w(row[2]) / 2.0)
    pad = half + 16.0
    width = pad * 2 + max(len(participants) - 1, 0) * col_w
    height = top + 36 + max(len(rows), 1) * row_h + 24
    xs = [pad + i * col_w for i in range(len(participants))]
    return {
        "participants": participants, "index": index, "rows": rows,
        "box_w": box_w, "top": top, "row_h": row_h,
        "width": width, "height": height, "xs": xs,
    }


def _sequence_hits(source: str) -> List[Dict[str, Any]]:
    geom = _sequence_geom(source)
    if not geom:
        return []
    top, box_w = geom["top"], geom["box_w"]
    hits: List[Dict[str, Any]] = []
    for i, (_pid, label) in enumerate(geom["participants"]):
        x = geom["xs"][i]
        kind, value = mermaid_node_action(label)
        hits.append({
            "x": x - box_w / 2, "y": top - 14, "w": float(box_w), "h": 28.0,
            "kind": kind, "value": value,
        })
    return hits


def _sequence_svg(source: str, *, interactive: bool, is_dark: bool = True) -> str:
    geom = _sequence_geom(source)
    if not geom:
        return ""
    participants, index, rows = geom["participants"], geom["index"], geom["rows"]
    box_w, top, row_h = geom["box_w"], geom["top"], geom["row_h"]
    width, height, xs = geom["width"], geom["height"], geom["xs"]
    fam = _svg_esc(_svg_sans_family())
    pal = mermaid_palette(is_dark)

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" height="{height:.0f}" '
        f'viewBox="0 0 {width:.0f} {height:.0f}" class="ai-mermaid-seq">',
        f'<rect x="0" y="0" width="{width:.0f}" height="{height:.0f}" fill="{pal["bg"]}"/>',
    ]
    for i, (_pid, label) in enumerate(participants):
        x = xs[i]
        bx = x - box_w / 2
        href = _node_href_attr(label) if interactive else ""
        parts.append(
            f'<line x1="{x}" y1="{top + 22}" x2="{x}" y2="{height - 12}" '
            f'stroke="{pal["lane"]}" stroke-dasharray="4 3"/>'
        )
        parts.append(
            f'<a{href}>'
            f'<rect x="{bx}" y="{top - 14}" width="{box_w}" height="28" rx="4" '
            f'fill="{pal["node_fill"]}" stroke="{pal["node_stroke"]}"/>'
            f'<text x="{x}" y="{top + 5}" text-anchor="middle" fill="{pal["node_text"]}" '
            f'font-size="11" font-family="{fam}">{_svg_esc(label[:28])}</text>'
            f"</a>"
        )

    y = top + 44
    for row in rows:
        if row[0] == "arrow":
            _src, _dst, arrow, msg = row[1], row[2], row[3], row[4]
            x1 = xs[index[_src]]
            x2 = xs[index[_dst]]
            dashed = " stroke-dasharray=\"5 3\"" if arrow.startswith("--") else ""
            tip = 8 if x2 >= x1 else -8
            parts.append(
                f'<line x1="{x1}" y1="{y}" x2="{x2 - tip}" y2="{y}" '
                f'stroke="{pal["arrow"]}" stroke-width="1.4"{dashed}/>'
            )
            parts.append(_svg_arrowhead(x1, y, x2, y, pal["arrow"]))
            mx = (x1 + x2) / 2
            parts.append(
                f'<text x="{mx}" y="{y - 6}" text-anchor="middle" fill="{pal["msg"]}" '
                f'font-size="10" font-family="{fam}">{_svg_esc(msg[:48])}</text>'
            )
        else:
            who, note = row[1], row[2]
            x = xs[index[who]]
            nw = _note_box_w(note)
            parts.append(
                f'<rect x="{x - nw / 2}" y="{y - 16}" width="{nw}" height="28" '
                f'rx="3" fill="{pal["note_fill"]}" stroke="{pal["note_stroke"]}"/>'
                f'<text x="{x}" y="{y + 3}" text-anchor="middle" fill="{pal["note_text"]}" '
                f'font-size="10" font-family="{fam}">{_svg_esc(note[:40])}</text>'
            )
        y += row_h

    parts.append("</svg>")
    return "".join(parts)


def _parse_flowchart(
    source: str,
) -> Tuple[Dict[str, str], List[str], List[Tuple[str, str, str]]]:
    nodes: Dict[str, str] = {}
    edges: List[Tuple[str, str, str]] = []
    order: List[str] = []

    def _add_node(nid: str, label: Optional[str]) -> None:
        key = nid.strip()
        if not key:
            return
        if key not in nodes:
            nodes[key] = (label or key).strip() or key
            order.append(key)
        elif label:
            nodes[key] = label.strip()

    for raw in source.splitlines():
        line = raw.strip().rstrip(";")
        if not line or line.lower().startswith("graph ") or line.lower().startswith("flowchart "):
            continue
        if line.startswith("%%") or line.lower().startswith("style "):
            continue
        found, linked = _flow_line(line)
        if (not found and _FLOW_ARROW_RE.match(line)
                and not _FLOW_KEYWORD_RE.match(line)):
            return {}, [], []  # better the source than a diagram without this link
        for nid, label in found:
            _add_node(nid, label)
        edges.extend(linked)
    return nodes, order, edges


def wrap_node_label(label: str, max_chars: int = 22) -> List[str]:
    """Word-wrap a flowchart node label so the SVG rectangle can grow."""
    text = re.sub(r"\s+", " ", str(label or "")).strip()
    if not text:
        return [""]
    lines: List[str] = []
    cur = ""

    def _flush() -> None:
        nonlocal cur
        if cur:
            lines.append(cur)
            cur = ""

    for word in text.split(" "):
        while len(word) > max_chars:
            room = max_chars - (len(cur) + (1 if cur else 0))
            if room < 1:
                _flush()
                room = max_chars
            if cur:
                cur += " "
            cur += word[:room]
            word = word[room:]
            _flush()
        if not word:
            continue
        trial = word if not cur else f"{cur} {word}"
        if len(trial) <= max_chars:
            cur = trial
        else:
            _flush()
            cur = word
    _flush()
    return lines or [""]


def _node_box_size(label: str) -> Tuple[float, float, List[str]]:
    """Return ``(width, height, wrapped_lines)`` for a flowchart node."""
    lines = wrap_node_label(label)
    longest = max((len(ln) for ln in lines), default=0)
    bw = float(max(72.0, min(156.0, 14.0 + 6.6 * longest)))
    bh = float(10.0 * 2 + 14.0 * max(len(lines), 1))
    return bw, bh, lines


def _node_ray_r(bw: float, bh: float, ux: float, uy: float) -> float:
    """Distance from node centre to the ellipse that bounds the rectangle."""
    hw, hh = bw / 2.0 + 2.0, bh / 2.0 + 2.0
    denom = math.hypot(ux * hh, uy * hw) or 1.0
    return (hw * hh) / denom


def _flowchart_geom(source: str) -> Optional[Dict[str, Any]]:
    nodes, order, edges = _parse_flowchart(source)
    if not nodes:
        return None
    sizes = {nid: _node_box_size(nodes[nid]) for nid in order}
    cols = min(4, max(1, len(order)))
    max_bw = max(sz[0] for sz in sizes.values())
    col_w = max(160.0, max_bw + 24.0)
    row_h: Dict[int, float] = {}
    for i, nid in enumerate(order):
        r = i // cols
        row_h[r] = max(row_h.get(r, 0.0), sizes[nid][1])
    max_half = max(sz[0] / 2.0 for sz in sizes.values())
    pad = max_half + 18.0
    top = 36.0
    row_cy: Dict[int, float] = {}
    y = top
    for r in range(max(row_h) + 1 if row_h else 0):
        h = row_h.get(r, 32.0)
        row_cy[r] = y + h / 2.0
        y += h + 28.0
    pos: Dict[str, Tuple[float, float]] = {}
    for i, nid in enumerate(order):
        c, r = i % cols, i // cols
        pos[nid] = (pad + c * col_w, row_cy[r])
    right = max(
        pos[nid][0] + sizes[nid][0] / 2.0 for nid in order
    )
    bottom = y - 28.0
    width = right + pad
    height = bottom + 24.0
    return {
        "nodes": nodes, "order": order, "edges": edges, "pos": pos,
        "sizes": sizes, "width": width, "height": height,
    }


def _flowchart_edge_paths(geom: Dict[str, Any]) -> List[Dict[str, Any]]:
    """Offset reverse edges so Core_0→Core_1 and Core_1→Core_0 counts do not stack."""
    edges, pos = geom["edges"], geom["pos"]
    pairs = {(src, dst) for src, dst, _lab in edges}
    paths: List[Dict[str, float]] = []
    for src, dst, label in edges:
        x1, y1 = pos[src]
        x2, y2 = pos[dst]
        dx, dy = x2 - x1, y2 - y1
        length = math.hypot(dx, dy) or 1.0
        ux, uy = dx / length, dy / length
        nx, ny = -uy, ux
        sep = 12.0 if (dst, src) in pairs else 0.0
        ox, oy = nx * sep, ny * sep
        src_bw, src_bh, _sl = geom["sizes"][src]
        dst_bw, dst_bh, _dl = geom["sizes"][dst]
        src_r = _node_ray_r(src_bw, src_bh, ux, uy)
        dst_r = _node_ray_r(dst_bw, dst_bh, ux, uy)
        sx = x1 + ux * src_r + ox
        sy = y1 + uy * src_r + oy
        ex = x2 - ux * dst_r + ox
        ey = y2 - uy * dst_r + oy
        extra = 10.0 if sep else 8.0
        paths.append({
            "sx": sx, "sy": sy, "ex": ex, "ey": ey,
            "lx": (sx + ex) / 2.0 + nx * extra,
            "ly": (sy + ey) / 2.0 + ny * extra,
            "label": label,
        })
    return paths


def _flowchart_hits(source: str) -> List[Dict[str, Any]]:
    geom = _flowchart_geom(source)
    if not geom:
        return []
    hits: List[Dict[str, Any]] = []
    for nid in geom["order"]:
        x, y = geom["pos"][nid]
        label = geom["nodes"][nid]
        bw, bh, _lines = geom["sizes"][nid]
        kind, value = mermaid_node_action(label)
        hits.append({
            "x": x - bw / 2, "y": y - bh / 2, "w": float(bw), "h": float(bh),
            "kind": kind, "value": value,
        })
    return hits


def _flowchart_svg(source: str, *, interactive: bool, is_dark: bool = True) -> str:
    geom = _flowchart_geom(source)
    if not geom:
        return ""
    nodes, order, pos = geom["nodes"], geom["order"], geom["pos"]
    width, height = geom["width"], geom["height"]
    fam = _svg_esc(_svg_sans_family())
    pal = mermaid_palette(is_dark)

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" height="{height:.0f}" '
        f'viewBox="0 0 {width:.0f} {height:.0f}" class="ai-mermaid-flow">',
        f'<rect x="0" y="0" width="{width:.0f}" height="{height:.0f}" fill="{pal["bg"]}"/>',
    ]
    for edge in _flowchart_edge_paths(geom):
        sx, sy, ex, ey = edge["sx"], edge["sy"], edge["ex"], edge["ey"]
        parts.append(
            f'<line x1="{sx:.1f}" y1="{sy:.1f}" x2="{ex:.1f}" y2="{ey:.1f}" '
            f'stroke="{pal["edge"]}" stroke-width="1.3"/>'
        )
        parts.append(_svg_arrowhead(sx, sy, ex, ey, pal["edge"]))
        label = str(edge.get("label") or "")
        if label:
            parts.append(
                f'<text x="{edge["lx"]:.1f}" y="{edge["ly"]:.1f}" text-anchor="middle" '
                f'fill="{pal["edge_label"]}" font-size="10" font-family="{fam}">'
                f"{_svg_esc(label[:16])}</text>"
            )
    for nid in order:
        x, y = pos[nid]
        label = nodes[nid]
        href = _node_href_attr(label) if interactive else ""
        bw, bh, lines = geom["sizes"][nid]
        y0 = y - bh / 2.0 + 10.0 + 11.0
        # Separate <text> nodes: Qt's SVG renderer ignores <tspan>, so a
        # single <text> with tspans paints empty rectangles on Desktop.
        labels = []
        for i, line in enumerate(lines):
            labels.append(
                f'<text x="{x:.1f}" y="{y0 + i * 14.0:.1f}" text-anchor="middle" '
                f'fill="{pal["node_text"]}" font-size="11" font-family="{fam}">'
                f"{_svg_esc(line)}</text>"
            )
        parts.append(
            f'<a{href}>'
            f'<rect x="{x - bw / 2:.1f}" y="{y - bh / 2:.1f}" width="{bw:.1f}" '
            f'height="{bh:.1f}" rx="6" fill="{pal["node_fill"]}" '
            f'stroke="{pal["node_stroke"]}"/>'
            f"{''.join(labels)}"
            f"</a>"
        )
    parts.append("</svg>")
    return "".join(parts)
