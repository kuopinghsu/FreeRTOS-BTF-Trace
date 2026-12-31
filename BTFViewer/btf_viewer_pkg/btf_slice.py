"""Export a cursor-range slice of a BTF text stream (Desktop + CLI)."""
from __future__ import annotations

import gzip
import os
from typing import Dict, Iterable, List, Optional, Set, Tuple

from .parser import (
    _SYNC_OBJECT_TARGETS, BtfTrace, _is_core_entity, _open_btf_text, _parse_task_name,
    TaskSegment, _try_parse_btf_int)


def filter_btf_text_to_range(text: str, lo: int, hi: int,
                             trace: Optional[BtfTrace] = None) -> Tuple[str, int]:
    """Keep ``#`` meta, ``C`` (set_frequency) lines, and events in ``[lo, hi]``.

    With *trace*, the same trace parsed, the tasks that run across ``lo`` or
    ``hi`` start or stop there."""
    if hi < lo:
        lo, hi = hi, lo
    return _slice_text(str(text or "").splitlines(), lo, hi, trace)


def filter_btf_file_to_range(filepath: str, lo: int, hi: int,
                             trace: Optional[BtfTrace] = None) -> Tuple[str, int]:
    """``filter_btf_text_to_range`` of a file, which is read again."""
    if hi < lo:
        lo, hi = hi, lo
    with _open_btf_text(filepath) as fh:
        return _slice_text(fh, lo, hi, trace)


def _slice_text(src: Iterable[str], lo: int, hi: int,
                trace: Optional[BtfTrace]) -> Tuple[str, int]:
    before, lines, kept, sources = _filter_btf_lines(src, lo, hi)
    starts, stops = _edge_lines(trace, lo, hi)
    lines = before + _core_lines(trace, lo, sources) + starts + lines + stops
    return "\n".join(lines) + ("\n" if lines else ""), kept + len(starts) + len(stops)


def _core_lines(trace: Optional[BtfTrace], lo: int, sources: Set[str]) -> List[str]:
    """Lines that tell the core of tasks that stopped before the slice.

    A resume can name the task that ran before instead of the core. For the
    first one of a core that task has no other line in the slice."""
    last: Dict[str, TaskSegment] = {}
    if sources:
        for seg in getattr(trace, "segments", None) or []:
            if seg.end <= lo and seg.task in sources:
                old = last.get(seg.task)
                if old is None or (seg.end, seg.start) >= (old.end, old.start):
                    last[seg.task] = seg
    return [f"{min(seg.end, lo - 1)},{seg.core},0,T,{seg.task},0,preempt,"
            for seg in last.values()]


def _edge_lines(trace: Optional[BtfTrace], lo: int, hi: int) -> Tuple[List[str], List[str]]:
    """Events for the tasks that run at the edges, which the lines between
    ``lo`` and ``hi`` alone do not tell."""
    starts: List[str] = []
    stops: List[str] = []
    if lo < hi:
        for seg in getattr(trace, "segments", None) or []:
            if seg.start < lo < seg.end:
                starts.append(f"{lo},{seg.core},0,T,{seg.task},0,resume,")
            if seg.start < hi < seg.end:
                stops.append(f"{hi},{seg.core},0,T,{seg.task},0,preempt,")
    return starts, stops


def write_btf_text(text: str, dest_path: str) -> None:
    """Write UTF-8 BTF; ``.gz`` destinations are gzip-compressed."""
    dest = os.path.abspath(dest_path)
    data = str(text or "").encode("utf-8")
    parent = os.path.dirname(dest)
    if parent:
        os.makedirs(parent, exist_ok=True)
    low = dest.lower()
    if low.endswith(".gz"):
        with gzip.open(dest, "wb") as fh:
            fh.write(data)
        return
    with open(dest, "wb") as fh:
        fh.write(data)


def reconstruct_btf_slice(trace: BtfTrace, lo: int, hi: int) -> Tuple[str, int]:
    """Build a best-effort BTF when the original source text is unavailable."""
    if hi < lo:
        lo, hi = hi, lo
    lines: List[str] = []
    for key, val in dict(getattr(trace, "meta", None) or {}).items():
        if key != "sliced":
            lines.append(f"#{key} {val}")
    scale = getattr(trace, "time_scale", "") or ""
    if scale and "timeScale" not in (getattr(trace, "meta", None) or {}):
        lines.append(f"#timeScale {scale}")
    lines.append(f"#sliced {lo}-{hi}")
    # (time, place, rank, line): within a tick, tasks stop before others start,
    # and everything else keeps its order, on which locks and intervals depend.
    # The switches of a core come first, or after the locks that the task that
    # ran before took or gave in this tick.
    sti = [ev for ev in getattr(trace, "sti_events", None) or []
           if lo <= int(ev.time) <= hi]
    switch_place: Dict[Tuple[int, str], int] = {}
    switched = set()
    for i, ev in enumerate(sti):
        at = (int(ev.time), str(ev.core or "Core_0"))
        if ev.target not in _SYNC_OBJECT_TARGETS or at in switched:
            continue
        if ev.runner:
            switched.add(at)
            switch_place.setdefault(at, 2 * i + 1)
        else:
            switch_place[at] = 2 * i + 3
    events: List[Tuple[int, int, int, str]] = []
    resumed = set()
    stops: List[Tuple[int, str, str]] = []
    for seg in getattr(trace, "segments", None) or []:
        start = int(seg.start)
        end = int(seg.end)
        if end < lo or start > hi:
            continue
        a = max(start, lo)
        b = min(end, hi)
        if a >= b:
            continue
        core = str(seg.core or "Core_0")
        name = str(seg.task).replace(",", " ")
        events.append((a, switch_place.get((a, core), 0), 1,
                       f"{a},{core},0,T,{name},0,resume,"))
        resumed.add((a, name))
        stops.append((b, core, name))
    for b, core, name in stops:
        # A task that goes on in the same tick, maybe on another core, only
        # resumes there: a preempt would end its new slice.
        if (b, name) not in resumed:
            events.append((b, switch_place.get((b, core), 0), 0,
                           f"{b},{core},0,T,{name},0,preempt,"))
    for i, ev in enumerate(sti):
        t = int(ev.time)
        note = str(ev.note or "").replace("\n", " ")
        events.append((
            t, 2 * i + 2, 0,
            f"{t},{ev.core or 'Core_0'},0,STI,{ev.target},0,{ev.event},{note}",
        ))
    for t in getattr(trace, "tick_sti_times", None) or []:
        ts = int(t)
        if lo <= ts <= hi:
            events.append((ts, 2 * len(sti) + 2, 0, f"{ts},Core_0,0,STI,TICK,0,trigger,"))
    events.sort(key=lambda row: row[:3])
    lines.extend(row[3] for row in events)
    return "\n".join(lines) + ("\n" if lines else ""), len(events)


def _filter_btf_lines(src: Iterable[str], lo: int, hi: int
                      ) -> Tuple[List[str], List[str], int, Set[str]]:
    """The header with the earlier task creations (their times are not part of
    what is drawn), the events in ``[lo, hi]``, how many these are, and the
    tasks that their resumes name instead of a core."""
    head: List[str] = [f"#sliced {lo}-{hi}"]
    out: List[str] = []
    kept = 0
    sources: Set[str] = set()
    for raw in src:
        line = str(raw).rstrip("\r\n")
        stripped = line.strip()
        if not stripped:
            continue
        if stripped[0] == "#":
            if stripped[1:].split(None, 1)[:1] != ["sliced"]:  # of an earlier slice
                head.append(stripped)
            continue
        parts = stripped.split(",", 8)
        if len(parts) < 4:
            continue
        ev_type = parts[3].strip()
        if ev_type == "C":
            head.append(stripped)
            continue
        t = _try_parse_btf_int(parts[0].strip())
        if t is None:
            continue
        if lo <= t <= hi:
            out.append(stripped)
            kept += 1
            if ev_type == "T" and len(parts) > 6 and parts[6].strip() == "resume":
                source = parts[1].strip()
                # A name like [1/5]Task has the core.
                if not _is_core_entity(source) and _parse_task_name(source)[0] is None:
                    sources.add(source)
        elif (t < lo and ev_type == "T" and len(parts) > 7
              and parts[7].strip()[:11].lower().startswith(("create", "task_create"))):
            head.append(stripped)
    return head, out, kept, sources
