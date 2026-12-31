"""Stable ``Task-N`` aliasing for the Export dialog's *Anonymize* option.

Lockstep with ``web/src/utils/anonymizeExport.js``.

One alias map is built per export from the trace's task set — ``sorted`` so web
and desktop agree on the numbering — then applied to every artifact the export
writes:

* the embedded / sliced raw BTF text (``anonymize_btf_text``);
* the bundled HTML report (``anonymize_report_html``);
* Perfetto ``thread_name`` / slice ``name`` fields, the bundled Trace Health,
  Investigation Findings and notebook JSON (``anonymize_json_strings``).

A task may have the name of a word that these formats use themselves (``mutex``,
``resume``, ``display``): only the places that can hold a task name are changed.

Only whole-token task-name occurrences are replaced (``ControlTask`` does not
match inside ``ControlTaskHelper``), so the alias is reversible by eye.
"""
from __future__ import annotations

import html
import re
from typing import Any, Callable, Dict, Iterable

from .config import _is_tag_sti_channel
from .parser import _is_idle_task_name, _parse_task_name, _unscheduled_task_reprs

ANON_PREFIX = "Task-"

# Words of the BTF format, which a task of the same name does not change.
_FIXED_META = frozenset({
    "version", "creator", "creationdate", "timescale", "sliced", "tickrate", "tick_rate",
    "tickratehz", "tick_rate_hz", "configtick_rate_hz",
})
_FIXED_CHANNELS = frozenset({
    "mutex", "sem", "queue", "task", "tick", "interval_start", "interval_stop",
    "interrupt_latency",
})
_NOTE_VERB_RE = re.compile(
    r"\s*(?:create|task_create|take|give|delete|send|recv|suspend|resume|set_priority|"
    r"priority_inherit|priority_disinherit|affinity_set)(?![\w.\-])", re.IGNORECASE)
_NOTE_NUMBER_RE = re.compile(
    r"((?<![\w.\-])(?:pri|tid|irq|ticks|hz):(?:0[xX][0-9a-fA-F]+|\d+))", re.IGNORECASE)
# Fields that hold a code or a time unit, not a name (most are Perfetto's).
_FIXED_JSON_KEYS = frozenset({
    "ph", "cat", "s", "displayTimeUnit", "timeScale", "time_scale"})
# What a report page shows is the text between its tags, and these attributes.
_HTML_MARKUP_RE = re.compile(
    r"<!--.*?-->|<(script|style)\b.*?</\1\s*>|<[^>]*>", re.IGNORECASE | re.DOTALL)
_HTML_SHOWN_ATTR_RE = re.compile(r"""(\s(?:title|aria-label|alt)=)("[^"]*"|'[^']*')""",
                                 re.IGNORECASE)
_HTML_ENTITY = r"&(?:#\d+|#[xX][0-9a-fA-F]+|\w+);"
_HTML_TITLE_TAG_RE = re.compile(r"<(/?)(h1|h2|th)\b")


def build_task_alias_map(names: Iterable[str],
                         unscheduled: Iterable[str] = ()) -> Dict[str, str]:
    """``{real_name: "Task-N"}`` for the unique, sorted, non-empty *names*.

    *unscheduled* names (tasks that never ran) are numbered after them, so they
    do not shift the aliases of the tasks on the timeline.
    """
    def _clean(items) -> set:
        return {str(n).strip() for n in (items or [])
                if n is not None and str(n).strip()}

    uniq = _clean(names)
    ordered = sorted(uniq) + sorted(_clean(unscheduled) - uniq)
    return {n: f"{ANON_PREFIX}{i}" for i, n in enumerate(ordered, 1)}


def trace_task_alias_map(trace: Any) -> Dict[str, str]:
    """The alias map of a loaded trace, without IDLE / TICK.

    Keyed on the **bare** task name (``Runner``, not ``Runner[1]``) — that is
    the token that actually appears in the raw BTF text (``[0/0001]Runner``,
    ``Runner[1]``, ``Runner(1)`` all contain it as a whole token), so an
    embedded or sliced trace really gets rewritten.
    """
    def _bare_names(reprs) -> set:
        names = set()
        for raw in reprs:
            nm = str(_parse_task_name(str(raw))[2] or "").strip()
            if nm and not _is_idle_task_name(nm) and nm != "TICK":
                names.add(nm)
        return names

    return build_task_alias_map(
        _bare_names(getattr(trace, "task_repr", {}).values()),
        _bare_names(_unscheduled_task_reprs(trace)))


def _alias_regex(names: Iterable[str], first: str = ""):
    # Longest first so a longer name wins over a prefix of it.
    ordered = sorted((re.escape(str(n)) for n in names if str(n)), key=len,
                     reverse=True)
    if not ordered:
        return None
    # No word char / hyphen / dot on either side → whole-identifier match only.
    # A dot or hyphen after the name belongs to it only if a word char follows
    # ("net.rx", but not "net." at the end of a sentence).
    rx = r"(?<![\w.\-])(?:" + "|".join(ordered) + r")(?!\w|[.\-]\w)"
    return re.compile(f"{rx}|{first}" if first else rx)


def anonymize_with_map(text: str, alias_map: Dict[str, str]) -> str:
    """Replace every whole-token task name in *text* with its ``Task-N`` alias."""
    if not text or not alias_map:
        return text if text is not None else ""
    rx = _alias_regex(alias_map.keys())
    if rx is None:
        return text
    return rx.sub(lambda m: alias_map.get(m.group(0), m.group(0)), str(text))


def _alias_swapper(alias_map: Dict[str, str]) -> Callable[[str], str]:
    """``anonymize_with_map`` for many short texts, most of them repeated."""
    rx = _alias_regex(alias_map.keys())
    seen: Dict[str, str] = {}

    def swap(text: str) -> str:
        out = seen.get(text)
        if out is None:
            out = rx.sub(lambda m: alias_map[m.group(0)], text) if rx else text
            if len(seen) < 100_000:
                seen[text] = out
        return out
    return swap


def _report_alias_regex(names: Iterable[str], first: str = ""):
    """Matches the names of a Statistics report: ``Name[id]`` anywhere, a name
    without an id only where no letter or digit goes on with it."""
    groups: Dict[tuple, list] = {}
    for name in sorted((str(n) for n in names if str(n)), key=len, reverse=True):
        has_id = name.endswith("]")
        groups.setdefault((not has_id, name[0]), []).append(
            re.escape(name[1:]) + ("" if has_id else r"(?![^\W_])"))
    if not groups:
        return None
    # Grouped by the first character: much faster with hundreds of tasks.
    # Names with an id come first, or "Run" would match inside "Run[1]".
    parts = [(r"(?<![^\W_])" if bare else "") + re.escape(char) + "(?:" + "|".join(tails) + ")"
             for (bare, char), tails in sorted(groups.items())]
    return re.compile("|".join(parts + ([first] if first else [])))


def report_text_anonymizer(alias_map: Dict[str, str]) -> Callable[[str], str]:
    """``text -> text`` for the short texts of a Statistics report. All names are
    replaced in one pass, so an alias is never taken for a name."""
    rx = _report_alias_regex(alias_map)
    seen: Dict[str, str] = {}

    def swap(text: str) -> str:
        out = seen.get(text)
        if out is None:
            out = rx.sub(lambda m: alias_map[m.group(0)], text) if rx else text
            if len(seen) < 100_000:
                seen[text] = out
        return out
    return swap


def anonymize_btf_text(text: str, alias_map: Dict[str, str]) -> str:
    """Rename the tasks of a BTF text: in the source and target columns of task
    events, in notes, and in free header lines."""
    if not text or not alias_map:
        return text if text is not None else ""
    swap = _alias_swapper(alias_map)
    notes: Dict[str, str] = {}

    def swap_note(note: str) -> str:
        out = notes.get(note)
        if out is None:
            verb = _NOTE_VERB_RE.match(note)
            head = verb.group(0) if verb else ""
            parts = _NOTE_NUMBER_RE.split(note[len(head):])
            parts[::2] = [swap(p) for p in parts[::2]]
            out = head + "".join(parts)
            if len(notes) < 100_000:
                notes[note] = out
        return out

    out = []
    for line in str(text).split("\n"):
        if line.lstrip()[:1] == "#":
            key = line.lstrip()[1:].split(None, 1)
            if key and key[0].lower() not in _FIXED_META:
                line = swap(line)
        else:
            cells = line.split(",", 7)
            kind = cells[3].strip() if len(cells) > 4 else ""
            if len(cells) < 7:
                # No event, so no field of it can be damaged.
                if kind != "C":
                    line = swap(line)
            elif kind != "C":
                target = cells[4].strip().lower()
                if kind != "STI":
                    cells[1] = swap(cells[1])
                    cells[4] = swap(cells[4])
                elif target not in _FIXED_CHANNELS and not _is_tag_sti_channel(target):
                    cells[4] = swap(cells[4])
                if len(cells) > 7:
                    cells[7] = swap_note(cells[7])
                line = ",".join(cells)
        out.append(line)
    return "\n".join(out)


def anonymize_report_html(page: str, alias_map: Dict[str, str], *,
                          stats_names: bool = False) -> str:
    """Rename the tasks in the visible text of an HTML report; its tags, styles
    and scripts stay as they are.

    *stats_names* is for the Statistics report itself: it matches names like
    ``report_text_anonymizer`` and leaves section and column titles alone, where
    that report has replaced the names already.
    """
    if not page or not alias_map:
        return page if page is not None else ""
    escaped = {html.escape(name): alias for name, alias in alias_map.items()}
    rx = (_report_alias_regex if stats_names else _alias_regex)(escaped, first=_HTML_ENTITY)

    def swap(text: str) -> str:
        return rx.sub(lambda m: escaped.get(m.group(0), m.group(0)), text)

    def swap_attr(m) -> str:
        return m.group(1) + swap(m.group(2))

    out = []
    pos = 0
    title = ""  # the title element that the text is in
    for m in _HTML_MARKUP_RE.finditer(page):
        text = page[pos:m.start()]
        out.append(text if title else swap(text))
        tag = m.group(0)
        if stats_names:
            edge = _HTML_TITLE_TAG_RE.match(tag)
            if edge and not edge.group(1):
                title = title or edge.group(2)
            elif edge and edge.group(2) == title:
                title = ""
        shown = "=" in tag and not m.group(1) and not tag.startswith("<!--")
        out.append(_HTML_SHOWN_ATTR_RE.sub(swap_attr, tag) if shown else tag)
        pos = m.end()
    out.append(swap(page[pos:]))
    return "".join(out)


def json_string_anonymizer(alias_map: Dict[str, str]) -> Callable[[Any], Any]:
    """``anonymize_json_strings`` for many structures: the names are prepared once."""
    swap = _alias_swapper(alias_map)

    def walk(obj: Any) -> Any:
        if isinstance(obj, str):
            return swap(obj)
        if isinstance(obj, list):
            return [walk(v) for v in obj]
        if isinstance(obj, tuple):
            return tuple(walk(v) for v in obj)
        if isinstance(obj, dict):
            return {k: v if k in _FIXED_JSON_KEYS else walk(v) for k, v in obj.items()}
        return obj
    return walk


def anonymize_json_strings(obj: Any, alias_map: Dict[str, str]) -> Any:
    """Recursively rewrite every string value in a JSON-able structure."""
    return json_string_anonymizer(alias_map)(obj)
