"""Deterministic timeline explore helpers (anomalies, worst events, scope).

Host harvest walks BTF slices; ranking and scope stay shared with
``web/src/utils/uxExplore.js``.
"""
from __future__ import annotations

import html
import math
import re
from bisect import bisect_right
from typing import Any, Dict, Iterable, Iterator, List, Optional, Sequence, Tuple

from .config import FINDING_SECTION_MAP
from .parser import (
    _deadline_limit_ns,
    _is_idle_task_name,
    _parse_task_name,
    _seg_fully_in_range,
    _seg_open_at_end,
    _task_display_name,
)
from .timeline_util import _common_time_scale, _format_time, _format_time_trim, _from_ns

KIND_SECTION = {
    "exec": "exec",
    "block": "block",
    "inter": "inter",
    "migration": "migrations",
    "period": "period",
    "task_core": "task_core",
    "wait_owner": "wait_owner",
    "task_health": "task_health",
    "response": "response",
    "preempt": "preempt_matrix",
    "isr": "anomalies",
    "idle": "cores",
    "cpu": "cores",
    "deadline": "deadline",
    "pattern": "patterns",
    "crit_path": "crit_path",
    "jitter": "jitter",
    "mutex_block": "mutex_block",
    "core_time": "core_time",
    "distrib": "distrib",
}

MUTEX_HANDOFF_SLACK_NS = 1_000_000
PERIOD_MISS_RATIO = 1.5
PERIOD_EXTRA_RATIO = 0.5
PERIOD_BURST_RATIO = 0.25
HEALTH_MARK = {"ok": "✓", "warn": "⚠", "fail": "❌"}
HEALTH_BAND_SECTION = {
    "execution": "exec",
    "blocking": "block",
    "period": "period",
    "migration": "migrations",
    "deadline": "deadline",
    "cpu": "tasks",
}

KIND_LABEL = {
    "exec": "execution",
    "block": "blocking",
    "inter": "inter-arrival",
    "migration": "migration",
    "response": "response",
    "preempt": "preemption",
    "isr": "ISR",
    "idle": "idle",
    "cpu": "CPU",
    "deadline": "deadline",
    "crit_path": "critical path",
    "pattern": "pattern",
    "jitter": "jitter",
    "mutex_block": "mutex blocking",
}

_ISR_RE = re.compile(r"(isr|irq|interrupt)", re.IGNORECASE)
CORE_TIME_BINS = 16
BURST_WINDOW_NS = 1_000_000


def format_burst_window_ns(window_ns: int) -> str:
    """Format a burst detector window that is always stored in nanoseconds."""
    ns = int(window_ns or 0)
    if ns <= 0:
        return "0 ns"
    if ns % 1_000_000_000 == 0:
        return f"{ns // 1_000_000_000} s"
    if ns % 1_000_000 == 0:
        return f"{ns // 1_000_000} ms"
    if ns % 1_000 == 0:
        return f"{ns // 1_000} µs"
    if ns >= 1_000_000:
        return f"{ns / 1_000_000:g} ms"
    if ns >= 1_000:
        return f"{ns / 1_000:g} µs"
    return f"{ns} ns"


def format_burst_reason(count: int, label: str, window_ns: int) -> str:
    stem = str(label or "").replace(" burst", "").strip() or "event"
    return f"{count:,} {stem}s within {format_burst_window_ns(window_ns)}"

_JUMP_ANY_CASE_RE = re.compile(r"jump:([0-9]+(?:\.[0-9]+)?)", re.IGNORECASE)
_TASK_LINK_RE = re.compile(r"\b([A-Za-z_][\w.-]*\[\d+\])")
_DELTA_RE = re.compile(
    r"^([+\-−])?\s*([\d.]+)\s*(?:(ns|µs|us|μs|ms|s|/s|%|pp)(/s)?)?$",
    re.IGNORECASE,
)
_UNIT_NS = {
    "ps": 0.001,
    "ns": 1.0,
    "us": 1000.0,
    "µs": 1000.0,
    "μs": 1000.0,
    "ms": 1_000_000.0,
    "s": 1_000_000_000.0,
}
_SUMMARY_STRIP_LABELS = (
    "Span",
    "Span (cursor range)",
    "Context switches",
    "Context switches /s",
    "Migrations (total)",
    "Migrations /s",
    "Missed ticks (est.)",
    "Response P99 (worst task)",
    "Mutex blocking (total)",
    "Mutex blocking /s",
    "Blocking time /s",
    "Deadline misses",
)
# Notation that genuinely applies to every compare table.
COMPARE_DELTA_FORMULA = (
    "Δ = Baseline A − Candidate B (positive means A is larger). "
    "— = unavailable (not zero). "
    "pp = percentage points."
)
# Metric shorthand — each term only appears in one or two tables, so it is
# folded into those tables' own notes rather than the all-tables banner.
COMPARE_METRIC_GLOSSARY = (
    "STI = software trace item; σ = util stddev; "
    "Dwell = avg on-CPU slice; Ping = A↔B core ping-pong; "
    "P99 = 99th percentile; /tick = per TICK period."
)
# Per-table note fragments (appended to the relevant _card notes).
COMPARE_NOTE_SIGMA = "σ = util stddev."
COMPARE_NOTE_MIGRATION = (
    "Dwell = avg on-CPU slice; Ping = A↔B core ping-pong; /tick = per TICK period."
)
COMPARE_NOTE_STI = "STI = software trace item."
COMPARE_NOTE_P99 = "P99 = 99th percentile."
COMPARE_NOTABLE_REL = 0.05
COMPARE_NOTABLE_TIME_NS = 50_000
COMPARE_NOTABLE_COUNT = 2
COMPARE_NOTABLE_COUNT_ABS = 50
COMPARE_NOTABLE_PP = 1.0
_TASK_PAREN_RE = re.compile(r"\(([^)]+)\)\s*$")
_VALUE_PAREN_RE = re.compile(r"\s*\([^)]*\)\s*$")


def percentile_index(n: int, p: float) -> int:
    """Index of the p-quantile in a sorted n-sample list (stats-table formula)."""
    if n <= 0:
        return 0
    pp = max(0.0, min(1.0, float(p)))
    return min(n - 1, max(0, math.ceil(n * pp) - 1))


def find_event_at_percentile(events: Sequence[dict], p: float) -> Optional[dict]:
    """Return the event at percentile *p* when sorted by duration."""
    rows = [e for e in (events or []) if isinstance(e, dict)]
    if not rows:
        return None
    ordered = sorted(rows, key=lambda e: float(e.get("duration") or 0))
    return ordered[percentile_index(len(ordered), p)]


def collect_worst_events(events: Sequence[dict], limit: int = 12) -> List[dict]:
    """Top-N longest exec / block / inter / heuristic-response episodes (deduped)."""
    lim = max(1, min(40, int(limit or 12)))
    seen: set = set()
    ranked: List[dict] = []
    rows = [
        e for e in (events or [])
        if isinstance(e, dict) and e.get("kind") in ("exec", "block", "inter", "response")
    ]
    if not any(e.get("kind") == "response" for e in rows):
        rows.extend(analyze_response_times(events).get("events") or [])
    rows.sort(key=lambda e: (-float(e.get("duration") or 0), float(e.get("start") or 0)))
    for ev in rows:
        key = (ev.get("kind"), ev.get("start"), ev.get("task") or ev.get("mk"))
        if key in seen:
            continue
        seen.add(key)
        ranked.append(dict(ev))
        if len(ranked) >= lim:
            break
    return ranked


def _deadline_misses(
    responses: Optional[Sequence[dict]], deadlines: Optional[dict], time_scale: str,
) -> Iterator[Tuple[dict, float]]:
    """The *responses* over their task's deadline, each with that limit.

    Settings store deadlines in nanoseconds; durations and the limits given
    here are in trace units.
    """
    limits: Dict[str, float] = {}
    for ev in (responses or []) if deadlines else []:
        mk = str(ev.get("mk") or "")
        if mk not in limits:
            limits[mk] = _from_ns(
                _deadline_limit_ns(deadlines, mk, str(ev.get("task") or "")), time_scale)
        if limits[mk] and int(ev.get("duration") or 0) > limits[mk]:
            yield ev, limits[mk]


def detect_timeline_anomalies(
    events: Sequence[dict],
    limit: Optional[int] = 12,
    mutex_waits: Optional[Sequence[dict]] = None,
    deadlines: Optional[dict] = None,
    time_scale: str = "ns",
    cpu_slices: Optional[Sequence[dict]] = None,
    lo: Optional[int] = None,
    hi: Optional[int] = None,
) -> List[dict]:
    """Flag long tails (mean+3σ or ≥ p99), bursts and missed *deadlines* (ns).

    *time_scale* is the unit of the event times (``trace.time_scale``).
    The longest *limit* are returned (40 at most), with ``None`` all of them.
    *cpu_slices* (``harvest_cpu_slices``) and the range *lo* … *hi* are for the
    busy cores; without them the slices that the range cuts are missing there.
    """
    lim = None if limit is None else max(1, min(40, int(limit or 12)))
    rows = [e for e in (events or []) if isinstance(e, dict)]
    flagged: List[dict] = []
    seen: set = set()

    def _add(ev: dict, reason: str) -> None:
        key = (ev.get("kind"), ev.get("start"), ev.get("task") or ev.get("mk"))
        if key in seen:
            return
        seen.add(key)
        item = dict(ev)
        item["reason"] = reason
        item["section"] = KIND_SECTION.get(str(ev.get("kind") or ""), "exec")
        flagged.append(item)

    by_group: Dict[Tuple[str, str], List[dict]] = {}
    for ev in rows:
        kind = str(ev.get("kind") or "")
        if kind not in ("exec", "block", "inter"):
            continue
        task = str(ev.get("task") or ev.get("mk") or "")
        by_group.setdefault((kind, task), []).append(ev)

    for (kind, task), group in by_group.items():
        if len(group) < 4:
            continue
        vals = sorted(float(e.get("duration") or 0) for e in group)
        n = len(vals)
        mean = sum(vals) / n
        var = sum((v - mean) ** 2 for v in vals) / n
        sigma = math.sqrt(var)
        p99 = vals[percentile_index(n, 0.99)]
        thresh = mean + 3.0 * sigma if sigma > 0 else p99
        label = KIND_LABEL.get(kind, kind)
        for ev in group:
            dur = float(ev.get("duration") or 0)
            if dur <= 0:
                continue
            if sigma > 0 and dur > thresh:
                _add(ev, f"{label} > mean+3σ for {task or 'task'}")
            elif dur >= p99 and dur >= mean:
                _add(ev, f"{label} ≥ p99 for {task or 'task'}")

    for kind in ("exec", "block"):
        pool = [e for e in rows if e.get("kind") == kind]
        if not pool:
            continue
        best = max(pool, key=lambda e: float(e.get("duration") or 0))
        if float(best.get("duration") or 0) > 0:
            _add(best, f"longest {KIND_LABEL.get(kind, kind)} in scope")

    bursts = _migration_bursts(rows, time_scale=time_scale)
    for ev in bursts:
        _add(ev, ev.get("reason") or "migration burst")
    for ev in _kind_bursts(rows, "block", BURST_WINDOW_NS, 4, "preemption burst", time_scale):
        _add(ev, ev.get("reason") or "preemption burst")
    for ev in _kind_bursts(rows, "inter", BURST_WINDOW_NS, 4, "wakeup burst", time_scale):
        _add(ev, ev.get("reason") or "wakeup burst")
    isr_rows = [e for e in rows if e.get("kind") == "exec" and _is_isr_name(e.get("task"))]
    for ev in _kind_bursts(isr_rows, "exec", BURST_WINDOW_NS, 3, "ISR burst", time_scale):
        item = dict(ev)
        item["kind"] = "isr"
        _add(item, ev.get("reason") or "ISR burst")
    resp_events = (analyze_response_times(rows).get("events") or [])
    if len(resp_events) >= 4:
        vals = sorted(float(e.get("duration") or 0) for e in resp_events)
        n = len(vals)
        mean = sum(vals) / n
        var = sum((v - mean) ** 2 for v in vals) / n
        sigma = math.sqrt(var)
        p99 = vals[percentile_index(n, 0.99)]
        thresh = mean + 3.0 * sigma if sigma > 0 else p99
        for ev in resp_events:
            dur = float(ev.get("duration") or 0)
            if dur <= 0:
                continue
            if sigma > 0 and dur > thresh:
                _add(ev, f"response > mean+3σ for {ev.get('task') or 'task'}")
            elif dur >= p99 and dur >= mean:
                _add(ev, f"response ≥ p99 for {ev.get('task') or 'task'}")
    if resp_events:
        best_r = max(resp_events, key=lambda e: float(e.get("duration") or 0))
        if float(best_r.get("duration") or 0) > 0:
            _add(best_r, "longest response in scope")
    waits = [w for w in (mutex_waits or []) if isinstance(w, dict)]
    waits.extend(e for e in rows if e.get("kind") == "mutex_block")
    if len(waits) >= 4:
        vals = sorted(float(w.get("duration") or 0) for w in waits)
        n = len(vals)
        mean = sum(vals) / n
        p99 = vals[percentile_index(n, 0.99)]
        for w in waits:
            dur = float(w.get("duration") or 0)
            if dur <= 0 or dur < p99 or dur < mean:
                continue
            item = dict(w)
            item["kind"] = "mutex_block"
            item["task"] = w.get("waiter") or w.get("task")
            item["mk"] = w.get("waiter_mk") or w.get("mk")
            _add(item, f"mutex wait spike on {w.get('object') or 'mutex'}")
    elif waits:
        best_w = max(waits, key=lambda e: float(e.get("duration") or 0))
        if float(best_w.get("duration") or 0) > 0:
            item = dict(best_w)
            item["kind"] = "mutex_block"
            item["task"] = best_w.get("waiter") or best_w.get("task")
            item["mk"] = best_w.get("waiter_mk") or best_w.get("mk")
            _add(item, f"mutex wait spike on {best_w.get('object') or 'mutex'}")
    for ev, limit_tu in _deadline_misses(resp_events, deadlines, time_scale):
        item = dict(ev)
        item["kind"] = "deadline"
        _add(item, f"deadline miss ({_format_time(int(ev['duration']), time_scale)} > "
                   f"{_format_time(limit_tu, time_scale)})")
    for ev in core_busy_anomalies(rows if cpu_slices is None else cpu_slices, lo=lo, hi=hi):
        _add(ev, ev.get("reason") or "CPU utilization spike")
    for ev in idle_gap_anomalies(rows):
        _add(ev, ev.get("reason") or "unusual idle")

    flagged.sort(
        key=lambda e: (-float(e.get("duration") or 0), float(e.get("start") or 0)))
    return flagged[:lim]


def best_finding_scope(
    finding: dict,
    events: Sequence[dict],
    time_min: float,
    time_max: float,
) -> Optional[dict]:
    """Propose a cursor window covering a finding's evidence or worst episode."""
    if not isinstance(finding, dict):
        return None
    tmin = float(time_min)
    tmax = float(time_max)
    if tmax <= tmin:
        return None
    times: List[float] = []
    for ev in finding.get("evidence") or []:
        if not isinstance(ev, dict):
            continue
        for key in ("time", "start", "stop"):
            try:
                if ev.get(key) is not None:
                    times.append(float(ev[key]))
            except (TypeError, ValueError):
                continue
    blob = f"{finding.get('title') or ''} {finding.get('text') or ''}"
    for m in _JUMP_ANY_CASE_RE.finditer(blob):
        try:
            times.append(float(m.group(1)))
        except (TypeError, ValueError):
            continue
    task = str(finding.get("task") or "").strip()
    if not task:
        m = _TASK_LINK_RE.search(blob)
        if m:
            task = m.group(1)
    section = "exec"
    reason = "Evidence times from the selected finding"
    matched: Optional[dict] = None
    if times:
        lo, hi = min(times), max(times)
        if task:
            nearby = [
                e for e in (events or [])
                if isinstance(e, dict)
                and _event_matches_task(e, task)
                and float(e.get("start") or 0) <= hi
                and float(e.get("stop") or e.get("start") or 0) >= lo
            ]
            if nearby:
                matched = max(nearby, key=lambda e: float(e.get("duration") or 0))
        if matched is None and not task and (events or []):
            mid = (lo + hi) / 2.0
            matched = min(
                (e for e in events if isinstance(e, dict)),
                key=lambda e: abs(float(e.get("start") or 0) - mid),
                default=None,
            )
    elif task:
        pool = [e for e in (events or []) if isinstance(e, dict) and _event_matches_task(e, task)]
        if pool:
            matched = max(pool, key=lambda e: float(e.get("duration") or 0))
            reason = f"Worst episode for {task}"
    # Not for a finding about a task: the longest episode is another task's.
    if matched is None and not task and (events or []):
        matched = max(
            (e for e in events if isinstance(e, dict)),
            key=lambda e: float(e.get("duration") or 0),
            default=None,
        )
        if matched is not None:
            reason = "Longest episode in scope"
    if times:
        lo, hi = min(times), max(times)
    elif matched is not None:
        lo = float(matched.get("start") or tmin)
        hi = float(matched.get("stop") or matched.get("start") or lo)
    else:
        return None
    if matched is not None:
        section = KIND_SECTION.get(str(matched.get("kind") or ""), "exec")
        if not task:
            task = str(matched.get("task") or "")
        lo = min(lo, float(matched.get("start") or lo))
        hi = max(hi, float(matched.get("stop") or hi))
        nearby = [
            e for e in (events or [])
            if isinstance(e, dict)
            and float(e.get("start") or 0) <= hi
            and float(e.get("stop") or e.get("start") or 0) >= lo
        ]
        reason = _scope_reason(nearby, task, reason)
    span = max(tmax - tmin, 1.0)
    pad = max(hi - lo, span * 0.01, 1000.0)
    lo = max(tmin, lo - pad)
    hi = min(tmax, hi + pad)
    if lo >= hi:
        hi = min(tmax, lo + max(pad, 1000.0))
        if lo >= hi:
            return None
    return {
        "lo": int(lo),
        "hi": int(hi),
        "reason": reason,
        "task": task,
        "section": section,
        "mk": str((matched or {}).get("mk") or ""),
    }


def finding_overlay_times(findings: Optional[Sequence[dict]], limit: int = 80) -> List[float]:
    """Timestamps to paint on the timeline for Analysis Findings (not user marks)."""
    times: List[float] = []
    seen = set()
    for finding in findings or []:
        if not isinstance(finding, dict):
            continue
        for ev in finding.get("evidence") or []:
            if not isinstance(ev, dict):
                continue
            for key in ("time", "start", "stop"):
                try:
                    if ev.get(key) is not None:
                        t = float(ev[key])
                    else:
                        continue
                except (TypeError, ValueError):
                    continue
                if t in seen:
                    continue
                seen.add(t)
                times.append(t)
        blob = f"{finding.get('title') or ''} {finding.get('text') or ''}"
        for m in _JUMP_ANY_CASE_RE.finditer(blob):
            try:
                t = float(m.group(1))
            except (TypeError, ValueError):
                continue
            if t in seen:
                continue
            seen.add(t)
            times.append(t)
        if len(times) >= limit:
            break
    return times[:limit]


def merge_incident_overlay_times(
    ux_events: Optional[Sequence[Any]],
    finding_times: Optional[Sequence[float]],
    *,
    include_anomalies: bool = True,
    limit: int = 120,
) -> List[float]:
    """Merge Findings timestamps with UX anomaly starts (Web incidentOverlay.js)."""
    lim = max(1, int(limit or 120))
    out: List[float] = []
    seen = set()
    for t in finding_times or []:
        try:
            n = float(t)
        except (TypeError, ValueError):
            continue
        if n in seen:
            continue
        seen.add(n)
        out.append(n)
        if len(out) >= lim:
            return out
    if not include_anomalies:
        return out
    for ev in ux_events or []:
        if not isinstance(ev, dict):
            continue
        raw = ev.get("jump_ns", ev.get("start", ev.get("time")))
        try:
            n = float(raw)
        except (TypeError, ValueError):
            continue
        if n in seen:
            continue
        seen.add(n)
        out.append(n)
        if len(out) >= lim:
            break
    return out


def finding_task(finding: dict) -> str:
    """The task a finding is about, or else the one it names first."""
    named = _TASK_LINK_RE.search(f"{finding.get('title') or ''} {finding.get('text') or ''}")
    return str(finding.get("task") or "").strip() or (named.group(1) if named else "")


def finding_worst_event(finding: dict, events: Optional[Sequence[dict]]) -> Optional[dict]:
    """The longest slice or off-CPU gap of the task a finding names first.

    None for findings about anything else: a share or rate over the whole scope
    has no single moment.
    """
    kind = FINDING_SECTION_MAP.get(str(finding.get("id") or ""))
    if kind not in ("exec", "block"):
        return None
    task = finding_task(finding)
    pool = [
        e for e in events or []
        if isinstance(e, dict) and e.get("kind") == kind and _event_matches_task(e, task)
    ]
    return max(pool, key=lambda e: float(e.get("duration") or 0), default=None)


def incident_overlay_times(
    findings: Optional[Sequence[dict]],
    events: Optional[Sequence[dict]],
    mutex_waits: Optional[Sequence[dict]] = None,
    deadlines: Optional[dict] = None,
    time_scale: str = "ns",
    cpu_slices: Optional[Sequence[dict]] = None,
    lo: Optional[int] = None,
    hi: Optional[int] = None,
) -> List[float]:
    """Times the timeline marks: the findings', then the Timeline Anomalies table's."""
    times = finding_overlay_times(findings)
    for finding in findings or []:
        if isinstance(finding, dict) and not finding_overlay_times([finding]):
            worst = finding_worst_event(finding, events)
            if worst is not None:
                times.append(float(worst["jump_ns"]))
    return merge_incident_overlay_times(
        detect_timeline_anomalies(events or [], mutex_waits=mutex_waits, deadlines=deadlines,
                                  time_scale=time_scale, cpu_slices=cpu_slices, lo=lo, hi=hi),
        times)


def task_inspector_line(
    task: Any = "",
    quality_warnings: Optional[Sequence[str]] = None,
) -> str:
    """Status-bar inspector: selected task plus first quality warning."""
    # Callers pass merge keys (``\\0id\\0name``); show Name[id], not NULs.
    name = _task_display_name(str(task or "").strip()) if str(task or "").strip() else ""
    parts = [f"Task {name}" if name else "No task selected"]
    for q in quality_warnings or []:
        text = str(q or "").strip()
        if text:
            parts.append(text[:96])
            break
    return " · ".join(parts)


def parse_signed_delta(text: Any) -> Optional[Tuple[float, str]]:
    """Parse a Trace Compare Δ cell into ``(signed, kind)``."""
    s = str(text or "").strip().replace("−", "-").replace(",", "")
    s = _VALUE_PAREN_RE.sub("", s).strip()
    if not s or s in ("—", "–", "-"):
        return None
    m = _DELTA_RE.match(s)
    if not m:
        return None
    sign = -1.0 if m.group(1) == "-" else 1.0
    try:
        val = float(m.group(2))
    except (TypeError, ValueError):
        return None
    unit = (m.group(3) or "").lower()
    per_s = bool(m.group(4))
    if unit in _UNIT_NS:
        signed_ns = sign * val * _UNIT_NS[unit]
        return signed_ns, ("rate" if per_s else "time")
    if unit in ("%", "pp"):
        return sign * val, "pct"
    if unit == "/s":
        return sign * val, "rate"
    return sign * val, "count"


def compare_delta_scale_family(text: Any) -> str:
    """Unit family for Summary-change bar length (do not mix ns with bare /s)."""
    s = str(text or "").strip().replace("−", "-").replace(",", "")
    s = _VALUE_PAREN_RE.sub("", s).strip()
    m = _DELTA_RE.match(s) if s else None
    if not m:
        return "count"
    unit = (m.group(3) or "").lower()
    if unit in _UNIT_NS:
        return "time_ns"
    if unit == "/s":
        return "per_s"
    if unit in ("%", "pp"):
        return "pct"
    return "count"


def compare_cell_sort_key(value: Any) -> Any:
    """Numeric/time-aware sort key for Trace Compare cells (Web parity)."""
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, (int, float)):
        if isinstance(value, float) and not math.isfinite(value):
            return float("-inf")
        return float(value)
    parsed = parse_signed_delta(value)
    if parsed is not None:
        return parsed[0]
    s = str(value or "").strip()
    if not s or s in ("—", "–", "-"):
        return float("-inf")
    return s.lower()


def compare_candidates_from_tables(tables: dict) -> List[dict]:
    """Normalize Desktop list-rows and Web object-rows into regression candidates."""
    if not isinstance(tables, dict):
        return []
    out: List[dict] = []
    for row in tables.get("summary") or []:
        label, delta, a_val, b_val = _row_cells(row, "label", "delta", 0, 3)
        if not label or _skip_summary_label(label):
            continue
        parsed = parse_signed_delta(delta)
        if parsed is None:
            continue
        signed, kind = parsed
        out.append({
            "label": label,
            "metric": "summary",
            "delta": str(delta),
            "signed": signed,
            "kind": kind,
            "a": a_val,
            "b": b_val,
        })
    for key, metric, name_idx, delta_idx, name_key, delta_key, a_idx, b_idx, a_key, b_key in (
        ("execution", "exec max", 0, 7, "name", "deltaMax", 5, 6, "maxA", "maxB"),
        ("blocking", "block avg", 0, 7, "name", "delta", 3, 4, "avgA", "avgB"),
        ("inter_arrival", "inter avg", 0, 7, "name", "delta", 3, 4, "avgA", "avgB"),
        ("interArrival", "inter avg", 0, 7, "name", "delta", 3, 4, "avgA", "avgB"),
        ("response", "response p99", 0, 3, "name", "delta", 1, 2, "a", "b"),
        ("mutex_block", "mutex block", 0, 3, "name", "delta", 1, 2, "a", "b"),
        ("mutexBlock", "mutex block", 0, 3, "name", "delta", 1, 2, "a", "b"),
        ("deadlines", "deadline misses", 0, 3, "name", "delta", 1, 2, "a", "b"),
    ):
        for row in tables.get(key) or []:
            name, delta, a_val, b_val = _row_cells(
                row, name_key, delta_key, name_idx, delta_idx, a_key, b_key, a_idx, b_idx)
            if not name:
                continue
            parsed = parse_signed_delta(delta)
            if parsed is None:
                continue
            signed, kind = parsed
            out.append({
                "label": f"{name} {metric}",
                "metric": metric,
                "delta": str(delta),
                "signed": signed,
                "kind": kind,
                "a": a_val,
                "b": b_val,
            })
    return out


def top_compare_regressions(candidates: Sequence[dict], limit: int = 4) -> List[dict]:
    """Largest A−B increases (A worse) among compare candidates."""
    lim = max(1, min(12, int(limit or 4)))
    worse = [
        dict(c) for c in (candidates or [])
        if isinstance(c, dict) and float(c.get("signed") or 0) > 0
    ]
    time_rows = [c for c in worse if c.get("kind") == "time"]
    other = [c for c in worse if c.get("kind") != "time"]
    time_rows.sort(key=lambda c: -abs(float(c.get("signed") or 0)))
    other.sort(key=lambda c: -abs(float(c.get("signed") or 0)))
    picked = time_rows[: max(0, lim - 1)]
    if other and len(picked) < lim:
        picked.append(other[0])
    if len(picked) < lim:
        for c in time_rows + other:
            if c not in picked:
                picked.append(c)
            if len(picked) >= lim:
                break
    return picked[:lim]


def compare_summary_strip(
    tables: dict,
    limit: int = 4,
    name_a: str = "",
    name_b: str = "",
) -> dict:
    """Headline deltas plus Notable Changes for the Compare dialog."""
    headline: List[dict] = []
    for row in (tables or {}).get("summary") or []:
        label, delta = _row_label_delta(row, "label", "delta", 0, 3)
        if label in _SUMMARY_STRIP_LABELS:
            headline.append({"label": label.replace(" (cursor range)", ""), "delta": str(delta)})
    notable = compare_notable_changes(tables, limit=limit, name_a=name_a, name_b=name_b)
    # Not from notable["rows"]: larger changes the other way can fill those.
    regs = list(notable.get("regressions") or [])
    imps = list(notable.get("improvements") or [])
    shared = list((tables or {}).get("shared_patterns") or [])
    why = str(notable.get("verdict") or "").strip()
    hint = compare_why({"regressions": regs, "shared_patterns": shared})
    if hint and not hint.startswith("No positive"):
        why = f"{why} {hint}".strip()
    return {
        "headline": headline,
        "regressions": regs,
        "improvements": imps,
        "notable": notable,
        "warnings": list(notable.get("warnings") or []),
        "shared_patterns": shared,
        "why": why or hint,
        "formula": COMPARE_DELTA_FORMULA,
    }


def compare_summary_decision_html(
    tables: dict,
    name_a: str = "",
    name_b: str = "",
    *, include_context: bool = True,
) -> str:
    """Dialog-matching regression result for the Trace Compare HTML Summary card."""
    data = compare_summary_strip(tables, 4, name_a, name_b)
    notable = data.get("notable") or {}
    identity = notable.get("identity") or {}
    id_a = identity.get("a") or {}
    id_b = identity.get("b") or {}
    cards = notable.get("cards") or {}
    regs = list(data.get("regressions") or [])
    n_reg = int(cards.get("regressions") or len(regs) or 0)
    n_imp = int(cards.get("improvements") or len(data.get("improvements") or []) or 0)
    n_warn = int(cards.get("warnings") or len(data.get("warnings") or []) or 0)
    top = regs[0] if regs else None
    nxt = str(notable.get("next_investigation") or "").strip()
    omitted = int(notable.get("small_omitted_count") or 0)
    sig_note = (
        "Showing engineering-significant deltas only (small changes omitted)"
        if (int(cards.get("significant") or 0) or omitted) else ""
    )
    label = str(notable.get("verdict_label") or "SIMILAR")
    tone = str(notable.get("verdict_tone") or "neutral")
    sentence = re.sub(r"^Overall:\s*", "", str(notable.get("verdict") or "")).strip()
    comparability = notable.get("comparability") or {}
    comp_warnings = list(comparability.get("warnings") or [])
    visible = bool(
        n_reg or n_imp or n_warn or top or nxt or comp_warnings or notable.get("verdict")
    )
    if not visible:
        return ""
    ident = (
        f"Baseline: {name_a or 'Baseline'} · Scope {id_a.get('span') or 'Full Trace'}"
        f"    |    Candidate: {name_b or 'Candidate'} · Scope "
        f"{id_b.get('span') or 'Full Trace'}"
    )
    mover = top or (list(data.get("improvements") or []) or [None])[0]
    mover_text = f"{mover.get('label')}: {mover.get('change')}" if mover else "—"
    glyph = {"regressed": "▲", "improved": "▼", "mixed": "◆"}.get(tone, "●")
    parts = ['<div class="compare-decision">']
    parts.append(
        '<div class="compare-cards">'
        f'<div class="compare-card tone-regressed"><span class="compare-card-k">'
        f'Regressions</span><span class="compare-card-v">{n_reg}</span></div>'
        f'<div class="compare-card tone-improved"><span class="compare-card-k">'
        f'Improvements</span><span class="compare-card-v">{n_imp}</span></div>'
        f'<div class="compare-card tone-warn"><span class="compare-card-k">'
        f'Warnings</span><span class="compare-card-v">{n_warn}</span></div>'
        f'<div class="compare-card compare-card-mover"><span class="compare-card-k">'
        f'Biggest mover</span><span class="compare-card-v">'
        f'{html.escape(mover_text)}</span></div>'
        "</div>"
    )
    if include_context and comp_warnings:
        parts.append('<div class="compare-comparability-warn">')
        parts.append(
            '<div class="compare-comparability-head">⚠ Traces may not be '
            'directly comparable</div><ul>'
        )
        for w in comp_warnings:
            parts.append(f"<li>{html.escape(str(w))}</li>")
        parts.append("</ul></div>")
    parts.append(
        f'<div class="compare-verdict-banner tone-{html.escape(tone)}">'
        f'<span class="compare-verdict-glyph">{glyph}</span>'
        f'<span class="compare-verdict-main">'
        f'<span class="compare-verdict-label">{html.escape(label)}</span>'
        + (f'<span class="compare-verdict-sentence">{html.escape(sentence)}</span>'
           if sentence else "")
        + "</span></div>"
    )
    if include_context:
        parts.append(f'<div class="compare-decision-identity">{html.escape(ident)}</div>')
    if nxt:
        parts.append('<div class="compare-next"><strong>Next</strong><span>' + html.escape((nxt[5:] if nxt.startswith('Next:') else nxt).strip()) + '</span></div>')
    if sig_note:
        parts.append(
            f'<div class="compare-decision-sig">{html.escape(sig_note)}</div>'
        )
    parts.append("</div>")
    return "".join(parts)


def _compare_summary_pair(tables: dict, prefix: str) -> Tuple[str, str]:
    for row in (tables or {}).get("summary") or []:
        label, _delta, a_val, b_val = _row_cells(row, "label", "delta", 0, 3)
        if label == prefix or (prefix == "Span" and label.startswith("Span")):
            return str(a_val if a_val is not None else "—"), str(b_val if b_val is not None else "—")
    return "—", "—"


def compare_tick_mode_warnings(name_a: str, name_b: str, mode_a: str, mode_b: str) -> List[str]:
    """Filename vs detection mismatches, or A/B tick-mode disagreement."""
    warnings: List[str] = []
    ma = str(mode_a or "").strip().upper()
    mb = str(mode_b or "").strip().upper()
    skip = {"", "—", "-", "UNKNOWN"}
    if ma not in skip and mb not in skip and ma != mb:
        warnings.append(
            f"Tick mode differs: Baseline A is {ma}, Candidate B is {mb}."
        )
    for name, mode, side in ((name_a, ma, "Baseline A"), (name_b, mb, "Candidate B")):
        low = str(name or "").lower()
        if "tickful" in low and mode == "TICKLESS":
            warnings.append(
                f"{side} filename suggests tickful, but detection is {mode}."
            )
        if "tickless" in low and mode == "TICK":
            warnings.append(
                f"{side} filename suggests tickless, but detection is {mode}."
            )
    return warnings


def _compare_metric_polarity(label: str, metric: str = "") -> Optional[str]:
    blob = f"{label} {metric}".lower()
    if "tick health" in blob or "tick mode" in blob:
        return None
    if "load balance score" in blob:
        return "better"
    if any(k in blob for k in (
        "response", "mutex", "deadline", "block", "migrat", "core gap",
        "context switch", "missed tick", "preempt", "ping", "σ", "sigma",
        "bounce", "affinity", "issues", "exec max",
    )):
        return "worse"
    if "inter" in blob:
        return "worse"
    return None


def _compare_change_is_significant(
    signed: float, kind: str, a_mag: Optional[float], b_mag: Optional[float],
) -> bool:
    mag = abs(float(signed or 0))
    if mag <= 0:
        return False
    base = max(float(a_mag or 0), float(b_mag or 0), 1e-12)
    rel = mag / base
    if kind == "time":
        return mag >= COMPARE_NOTABLE_TIME_NS or rel >= COMPARE_NOTABLE_REL
    if kind == "pct":
        return mag >= COMPARE_NOTABLE_PP
    if kind == "count":
        return mag >= COMPARE_NOTABLE_COUNT_ABS or (
            mag >= COMPARE_NOTABLE_COUNT and rel >= COMPARE_NOTABLE_REL)
    if kind == "rate":
        return rel >= COMPARE_NOTABLE_REL
    return rel >= COMPARE_NOTABLE_REL


def _compare_status(polarity: Optional[str], signed: float) -> str:
    if polarity == "worse":
        if signed < 0:
            return "Regressed"
        if signed > 0:
            return "Improved"
    elif polarity == "better":
        if signed > 0:
            return "Regressed"
        if signed < 0:
            return "Improved"
    return "Changed"


def _flip_delta_text(text: Any) -> str:
    s = str(text or "").strip()
    if not s or s in ("—", "–", "0", "0.0"):
        return s
    if s[0] == "+":
        return "−" + s[1:]
    if s[0] in "-−":
        return "+" + s[1:]
    return "+" + s


def _cell_magnitude(text: Any) -> Optional[float]:
    parsed = parse_signed_delta(text)
    if parsed is None:
        return None
    return abs(float(parsed[0]))


def _task_from_cell(text: Any) -> str:
    m = _TASK_PAREN_RE.search(str(text or ""))
    return m.group(1).strip() if m else ""


# Compare metric / label → Statistics section id (Desktop + Web lockstep).
COMPARE_INVESTIGATE_FALLBACK_SECTION = "response"
COMPARE_SECTION_LABELS: Dict[str, str] = {
    "response": "Response Time",
    "exec": "Execution Time",
    "block": "Off-CPU Gap",
    "inter": "Inter-Arrival Time",
    "mutex_block": "Mutex Blocking",
    "deadline": "Deadlines / CPU budget",
    "migrations": "Core Migrations",
    "cores": "Core Utilization",
    "health": "Trace Health (TICK)",
    "preempt_matrix": "Preemption Chain",
    "switch_overhead": "Switch Overhead",
    "sync": "Sync",
}

_COMPARE_METRIC_SECTION: Dict[str, str] = {
    "response p99": "response",
    "exec max": "exec",
    "block avg": "block",
    "inter avg": "inter",
    "mutex block": "mutex_block",
    "deadline misses": "deadline",
    "summary": "",  # resolved from label keywords
}


def compare_section_for_metric(label: str = "", metric: str = "") -> str:
    """Map a Compare row label/metric to a Statistics section id."""
    met = str(metric or "").strip().lower()
    if met in _COMPARE_METRIC_SECTION and _COMPARE_METRIC_SECTION[met]:
        return _COMPARE_METRIC_SECTION[met]
    blob = f"{label} {metric}".lower()
    if "response" in blob:
        return "response"
    if "exec" in blob:
        return "exec"
    if "mutex" in blob:
        return "mutex_block"
    if "deadline" in blob or "budget" in blob:
        return "deadline"
    if "block" in blob:
        return "block"
    if "inter" in blob:
        return "inter"
    if "migrat" in blob or "ping" in blob or "dwell" in blob:
        return "migrations"
    if "load balance" in blob or "core util" in blob or "utilisation" in blob or "utilization" in blob:
        return "cores"
    if "tick" in blob or "missed" in blob:
        return "health"
    if "preempt" in blob:
        return "preempt_matrix"
    if "context switch" in blob or "switch" in blob:
        return "switch_overhead"
    if "sync" in blob or "bounce" in blob:
        return "sync"
    return COMPARE_INVESTIGATE_FALLBACK_SECTION


def compare_task_for_row(
    label: str = "",
    metric: str = "",
    a: Any = None,
    b: Any = None,
) -> str:
    """Best-effort task name from a Compare notable/candidate row."""
    for cell in (a, b):
        t = _task_from_cell(cell)
        if t:
            return t
    lab = str(label or "").strip()
    met = str(metric or "").strip()
    if lab and met and met.lower() != "summary":
        # Labels are ``"{name} {metric}"`` for per-task Compare tables.
        suffix = f" {met}"
        if lab.lower().endswith(suffix.lower()):
            name = lab[: -len(suffix)].strip()
            if name:
                return name
    # ``Response P99 (TaskName)`` style in the label itself
    return _task_from_cell(lab)


def compare_investigate_target(notable: Optional[dict] = None) -> dict:
    """Pick Statistics section (+ optional task) for Compare Investigate buttons.

    Prefer largest Regressed row, else largest Improved, else Response Time.
    """
    data = notable if isinstance(notable, dict) else {}
    rows = [r for r in (data.get("rows") or []) if isinstance(r, dict)]
    regs = [r for r in rows if r.get("status") == "Regressed"]
    imps = [r for r in rows if r.get("status") == "Improved"]
    pick = regs[0] if regs else (imps[0] if imps else None)
    if pick is None:
        sid = COMPARE_INVESTIGATE_FALLBACK_SECTION
        return {
            "section_id": sid,
            "section": sid,
            "task": "",
            "label": "",
            "section_label": COMPARE_SECTION_LABELS.get(sid, sid),
        }
    sid = str(pick.get("section") or "").strip() or compare_section_for_metric(
        str(pick.get("label") or ""), str(pick.get("metric") or ""))
    task = str(pick.get("task") or "").strip() or compare_task_for_row(
        str(pick.get("label") or ""),
        str(pick.get("metric") or ""),
        pick.get("a"),
        pick.get("b"),
    )
    label = str(pick.get("label") or "")
    return {
        "section_id": sid,
        "section": sid,
        "task": task,
        "label": label,
        "section_label": COMPARE_SECTION_LABELS.get(sid, sid),
    }


def _extra_summary_candidates(tables: dict) -> List[dict]:
    extra: List[dict] = []
    for row in (tables or {}).get("summary") or []:
        label, delta, a_val, b_val = _row_cells(row, "label", "delta", 0, 3)
        low = label.lower()
        if "load balance score" not in low and not (
            "load balance" in low and ("σ" in label or "sigma" in low)
        ):
            continue
        parsed = parse_signed_delta(delta)
        if parsed is None:
            continue
        signed, kind = parsed
        extra.append({
            "label": label,
            "metric": "summary",
            "delta": str(delta),
            "signed": signed,
            "kind": kind,
            "a": a_val,
            "b": b_val,
        })
    return extra


def compare_trace_shape_warnings(
    cores_a, cores_b, task_names_a, task_names_b, span_a_ns, span_b_ns,
) -> List[str]:
    """Flag structural mismatches that make an A/B trace comparison unreliable.

    Returns human-readable warning strings (empty when the two traces are
    structurally similar enough to compare): different CPU-core count,
    substantially different task sets (<60% shared names), or trace spans
    that differ by more than 4x.
    """
    out: List[str] = []
    n_ca, n_cb = int(cores_a or 0), int(cores_b or 0)
    if n_ca and n_cb and n_ca != n_cb:
        out.append(
            f"Core count differs — Baseline A ran on {n_ca} core(s), "
            f"Candidate B on {n_cb}. Per-core, migration and load-balance "
            f"metrics are not directly comparable."
        )
    set_a = {str(t) for t in (task_names_a or []) if str(t)}
    set_b = {str(t) for t in (task_names_b or []) if str(t)}
    if set_a and set_b:
        inter, union = set_a & set_b, set_a | set_b
        jaccard = len(inter) / len(union) if union else 1.0
        if jaccard < 0.6:
            bits: List[str] = []
            only_a, only_b = sorted(set_a - set_b)[:3], sorted(set_b - set_a)[:3]
            if only_a:
                bits.append("only in A: " + ", ".join(only_a))
            if only_b:
                bits.append("only in B: " + ", ".join(only_b))
            tail = (" " + "; ".join(bits) + ".") if bits else ""
            out.append(
                f"Task sets differ substantially — {len(inter)}/{len(union)} "
                f"task names in common ({jaccard * 100:.0f}%).{tail}"
            )
    span_a, span_b = float(span_a_ns or 0.0), float(span_b_ns or 0.0)
    hi, lo = max(span_a, span_b), min(span_a, span_b)
    if lo > 0 and hi / lo > 4.0:
        out.append(
            f"Trace durations differ by {hi / lo:.1f}× — rates and "
            f"totals across such different spans may be misleading."
        )
    return out


def compare_notable_changes(
    tables: dict,
    limit: int = 8,
    name_a: str = "",
    name_b: str = "",
) -> dict:
    """Verdict, status cards, and thresholded Improved/Regressed rows.

    Status is Candidate B vs Baseline A. Table Δ stays ``A − B``.
    Changes below the absolute+relative threshold are omitted (small);
    returned rows are marked ``significance: engineering``.
    """
    lim = max(1, min(16, int(limit or 8)))
    cands = list(compare_candidates_from_tables(tables)) + _extra_summary_candidates(tables)
    classified: List[dict] = []
    small_omitted = 0
    for cand in cands:
        if not isinstance(cand, dict):
            continue
        signed = float(cand.get("signed") or 0)
        kind = str(cand.get("kind") or "count")
        a_mag = _cell_magnitude(cand.get("a"))
        b_mag = _cell_magnitude(cand.get("b"))
        if abs(signed) <= 0:
            continue
        if not _compare_change_is_significant(signed, kind, a_mag, b_mag):
            small_omitted += 1
            continue
        polarity = _compare_metric_polarity(
            str(cand.get("label") or ""), str(cand.get("metric") or ""))
        status = _compare_status(polarity, signed)
        a_txt = "—" if cand.get("a") is None else str(cand.get("a"))
        b_txt = "—" if cand.get("b") is None else str(cand.get("b"))
        delta_txt = str(cand.get("delta") or "")
        if a_mag and a_mag > 0:
            rel_signed = 100.0 * (-signed) / a_mag
            change = f"{_flip_delta_text(delta_txt)} / {rel_signed:+.1f}%"
        else:
            change = _flip_delta_text(delta_txt)
        label = str(cand.get("label") or "")
        metric = str(cand.get("metric") or "")
        classified.append({
            "status": status,
            "label": label,
            "metric": metric,
            "a": a_txt,
            "b": b_txt,
            "delta": delta_txt,
            "change": change,
            "signed": signed,
            "kind": kind,
            "significance": "engineering",
            "section": compare_section_for_metric(label, metric),
            "task": compare_task_for_row(label, metric, a_txt, b_txt),
        })
    classified.sort(key=lambda r: -abs(float(r.get("signed") or 0)))
    warnings = compare_tick_mode_warnings(
        name_a, name_b, *_compare_summary_pair(tables, "Tick mode"))
    p99_a, p99_b = _compare_summary_pair(tables, "Response P99 (worst task)")
    task_a = _task_from_cell(p99_a)
    task_b = _task_from_cell(p99_b)
    if task_a and task_b and task_a != task_b:
        warnings.append(
            "Worst response P99 compares different tasks "
            f"(Baseline A: {task_a}, Candidate B: {task_b})."
        )
    n_reg = sum(1 for r in classified if r["status"] == "Regressed")
    n_imp = sum(1 for r in classified if r["status"] == "Improved")
    cards = {
        "regressions": n_reg,
        "improvements": n_imp,
        "significant": len(classified),
        "warnings": len(warnings),
    }
    rows = classified[:lim]
    regs = [r for r in classified if r["status"] == "Regressed"]
    imps = [r for r in classified if r["status"] == "Improved"]
    tick_note = (
        " Tick-mode detection requires verification."
        if any("tick" in w.lower() for w in warnings) else ""
    )
    next_investigation = ""
    if n_reg and n_imp:
        verdict = (
            f"Overall: Mixed — Candidate B has {n_reg} regression(s) and "
            f"{n_imp} improvement(s) above threshold.{tick_note}"
        )
        next_investigation = (
            "Next: Investigate on Candidate for the largest regression, "
            "then verify on Timeline Evidence"
        )
    elif n_reg:
        top = regs[0]
        verdict = (
            f"Overall: Candidate B regressed on {top['label']} "
            f"({top['change']}).{tick_note}"
        )
        if warnings:
            next_investigation = (
                "Next: Investigate on Candidate for the largest regression, "
                "then verify on Timeline Evidence"
            )
    elif n_imp:
        top = imps[0]
        verdict = (
            f"Overall: Candidate B improved on {top['label']} "
            f"({top['change']}).{tick_note}"
        )
        if warnings:
            next_investigation = (
                "Next: Spot-check Response P99 and Migration rate "
                "if you still expect a change"
            )
    elif warnings:
        verdict = f"Overall: Mostly similar. {warnings[0]}"
        next_investigation = (
            "Next: Spot-check Response P99 and Migration rate "
            "if you still expect a change"
        )
    else:
        verdict = (
            "Overall: Mostly similar; no significant improvements or "
            "regressions above the compare threshold."
        )
        next_investigation = (
            "Next: Spot-check Response P99 and Migration rate "
            "if you still expect a change"
        )
    span_a, span_b = _compare_summary_pair(tables, "Span")
    mode_a, mode_b = _compare_summary_pair(tables, "Tick mode")

    # Structured verdict (one-word label + tone + top-change bullets) so the
    # UI can show a scannable result instead of a long prose sentence.
    if n_reg and n_imp:
        verdict_label = "MIXED"
    elif n_reg:
        verdict_label = "REGRESSED"
    elif n_imp:
        verdict_label = "IMPROVED"
    else:
        verdict_label = "SIMILAR"
    verdict_tone = {
        "MIXED": "mixed", "REGRESSED": "regressed",
        "IMPROVED": "improved", "SIMILAR": "neutral",
    }[verdict_label]
    verdict_bullets = [
        {"label": r["label"], "change": r["change"], "status": r["status"]}
        for r in classified[:3]
    ]

    # Comparability check — flag structural mismatches (core count, task set,
    # span) that make an A/B comparison unreliable.  `shape` is injected by
    # the table builder / dialog, which have the raw traces.
    shape = tables.get("shape") if isinstance(tables, dict) else None
    comparability_warnings: List[str] = []
    if isinstance(shape, dict) and shape:
        comparability_warnings = compare_trace_shape_warnings(
            shape.get("cores_a"), shape.get("cores_b"),
            shape.get("task_names_a"), shape.get("task_names_b"),
            shape.get("span_a_ns"), shape.get("span_b_ns"),
        )
    cards["comparability"] = len(comparability_warnings)

    return {
        "verdict": verdict.strip(),
        "verdict_label": verdict_label,
        "verdict_tone": verdict_tone,
        "verdict_bullets": verdict_bullets,
        "comparability": {
            "comparable": not comparability_warnings,
            "warnings": comparability_warnings,
        },
        "formula": COMPARE_DELTA_FORMULA,
        "identity": {
            "a": {"file": name_a or "Trace A", "span": span_a, "tick_mode": mode_a},
            "b": {"file": name_b or "Trace B", "span": span_b, "tick_mode": mode_b},
        },
        "cards": cards,
        "rows": rows,
        "regressions": regs[:lim],
        "improvements": imps[:lim],
        "warnings": warnings,
        "next_investigation": next_investigation,
        "small_omitted_count": small_omitted,
        "investigate": compare_investigate_target({"rows": regs[:1] or imps[:1]}),
    }


COMPARE_MIG_VIEWS = ("count", "dwell", "cores")
COMPARE_MIG_FILTERS = ("top", "changed", "regressed", "all")
_MIG_VIEW_SPEC = {
    "count": {
        "headers": ["Task", "Migr A", "Migr B", "Δ", "Rate A", "Rate B", "Rate Δ"],
        "idx": (0, 1, 2, 3, 4, 5, 6),
        "keys": ("name", "migrationsA", "migrationsB", "delta", "rateA", "rateB", "rateDelta"),
    },
    "dwell": {
        "headers": ["Task", "Dwell A", "Dwell B", "Dwell Δ", "Ping A", "Ping B"],
        "idx": (0, 7, 8, 9, 10, 11),
        "keys": ("name", "dwellA", "dwellB", "dwellDelta", "pingA", "pingB"),
    },
    "cores": {
        "headers": ["Task", "Cores A", "Cores B", "Primary A", "Primary B"],
        "idx": (0, 12, 13, 14, 15),
        "keys": ("name", "coresA", "coresB", "primaryA", "primaryB"),
    },
}
_MIG_FAMILY_RE = re.compile(r"^([A-Za-z_][\w.-]*)")


def compare_core_util_chart_rows(tables: dict) -> List[dict]:
    """Numeric core-util pairs for the paired-bar chart."""
    rows = (tables or {}).get("core_util") or (tables or {}).get("coreUtil") or []
    out: List[dict] = []
    for row in rows:
        if isinstance(row, dict):
            label = str(row.get("core") or row.get("label") or "")
            a_raw = row.get("utilA") if "utilA" in row else row.get("a")
            b_raw = row.get("utilB") if "utilB" in row else row.get("b")
        elif isinstance(row, (list, tuple)) and len(row) >= 3:
            label = str(row[0] or "")
            a_raw, b_raw = row[1], row[2]
        else:
            continue
        if not label:
            continue
        out.append({
            "label": label,
            "a": _cell_magnitude(a_raw) or 0.0,
            "b": _cell_magnitude(b_raw) or 0.0,
        })
    return out


def compare_p99_delta_chart_rows(tables: dict, limit: int = 12) -> List[dict]:
    """Largest Response P99 candidate changes (B − A) for the diverging chart."""
    lim = max(1, min(24, int(limit or 12)))
    rows = (tables or {}).get("response") or []
    out: List[dict] = []
    for row in rows:
        if isinstance(row, dict):
            label = str(row.get("name") or row.get("label") or "")
            delta = row.get("delta")
        elif isinstance(row, (list, tuple)) and len(row) >= 4:
            label = str(row[0] or "")
            delta = row[3]
        else:
            continue
        parsed = parse_signed_delta(delta)
        if parsed is None or not label:
            continue
        signed, _kind = parsed
        cand = -signed
        if cand == 0:
            continue
        status = "Regressed" if cand > 0 else "Improved"
        out.append({
            "label": label,
            "signed": signed,
            "cand": cand,
            "status": status,
            "delta": str(delta),
            "change": _flip_delta_text(delta),
        })
    out.sort(key=lambda r: -abs(float(r.get("cand") or 0)))
    return out[:lim]


# Longest row label of a compare chart: "Response P99 (worst task)" has 25.
COMPARE_CHART_LABEL_CHARS = 26


def compare_p99_delta_chart_svg(
    rows: Sequence[dict],
    width: int = 640,
    *,
    title: str = "Response P99 change",
    axis: tuple = ("Improved", "Regressed"),
    tint_axis: bool = True,
    subtitle: str = "Candidate B − Baseline A",
    change_w: int = 88,
) -> str:
    """Diverging bars around zero (Candidate B − Baseline A).

    Bar paint follows *direction* (left/minus → ``--series-a``, right/plus →
    ``--series-b``), matching the other compare charts. *tint_axis* colours the
    Improved/Regressed axis words with the matching series text tones.
    """
    items = [r for r in (rows or []) if isinstance(r, dict)]
    if not items:
        return ""
    w = max(280, int(width or 640))
    pad = 12
    labels = [str(r.get("label") or "") for r in items]
    labels = [s if len(s) <= COMPARE_CHART_LABEL_CHARS
              else s[:COMPARE_CHART_LABEL_CHARS - 1] + "…" for s in labels]
    label_w = max(96, pad + 6 * max(len(s) for s in labels) + 4)
    row_h = 22
    header = 44
    change_w = max(48, int(change_w or 88))
    h = header + len(items) * row_h + 16
    max_v = max((abs(float(r.get("cand") or 0)) for r in items), default=1.0) or 1.0
    plot_w = max(80.0, w - label_w - pad - change_w)
    mid = label_w + plot_w / 2.0
    half = plot_w / 2.0
    axis_y = 34
    axis_left, axis_right = (list(axis) + ["", ""])[:2]
    left_cls = "cmp-chart-improved" if tint_axis else "cmp-chart-sub"
    right_cls = "cmp-chart-regressed" if tint_axis else "cmp-chart-sub"
    sub = str(subtitle or "Candidate B − Baseline A")
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" '
        f'width="{w}" height="{h}" role="img" '
        f'aria-label="{html.escape(title)} Candidate B minus Baseline A">',
        f'<text class="cmp-chart-title" x="{pad}" y="16" font-size="12" font-weight="600">'
        f"{html.escape(title)}</text>",
        f'<text class="cmp-chart-sub" x="{w - pad}" y="16" text-anchor="end" font-size="11">'
        f"{html.escape(sub)}</text>",
        f'<text class="{left_cls}" x="{label_w:.1f}" y="{axis_y}" font-size="9">'
        f"{html.escape(axis_left)}</text>",
        f'<text class="{right_cls}" x="{label_w + plot_w:.1f}" y="{axis_y}" '
        f'text-anchor="end" font-size="9">{html.escape(axis_right)}</text>',
        f'<line class="cmp-chart-axis" x1="{mid:.1f}" y1="{header - 2}" x2="{mid:.1f}" '
        f'y2="{h - 10}" stroke-width="1"/>',
    ]
    for i, row in enumerate(items):
        y = header + i * row_h
        lab = html.escape(labels[i])
        cand = float(row.get("cand") or 0)
        bar_w = abs(cand) / max_v * half
        # Directional blue series (not improved/regressed green/red).
        tone = "plus" if cand >= 0 else "minus"
        x = mid if cand >= 0 else mid - bar_w
        parts.append(
            f'<text class="cmp-chart-label" x="{pad}" y="{y + 14}" font-size="11">{lab}</text>'
        )
        parts.append(
            f'<rect class="cmp-chart-bar {tone}" x="{x:.1f}" y="{y + 4}" '
            f'width="{max(bar_w, 0.8):.1f}" height="10" rx="5"/>'
        )
        parts.append(
            f'<text class="cmp-chart-value" x="{mid + half + 8:.1f}" y="{y + 14}" '
            f'font-size="10">{html.escape(str(row.get("change") or ""))}</text>'
        )
    parts.append("</svg>")
    return "".join(parts)


def _mig_name(row) -> str:
    if isinstance(row, dict):
        return str(row.get("name") or row.get("label") or "")
    if isinstance(row, (list, tuple)) and row:
        return str(row[0] or "")
    return ""


def _mig_family(name: str) -> str:
    m = _MIG_FAMILY_RE.match(str(name or "").strip())
    return m.group(1) if m else str(name or "").strip()


def _mig_delta_num(row) -> float:
    raw = None
    if isinstance(row, dict):
        raw = row.get("delta")
    elif isinstance(row, (list, tuple)) and len(row) > 3:
        raw = row[3]
    try:
        return float(raw or 0)
    except (TypeError, ValueError):
        parsed = parse_signed_delta(raw)
        return float(parsed[0]) if parsed else 0.0


def compare_migration_families(rows: Sequence) -> List[str]:
    fams = {_mig_family(_mig_name(r)) for r in (rows or []) if _mig_name(r)}
    return sorted(f for f in fams if f)


def _mig_project(row, spec: dict) -> dict:
    if isinstance(row, dict):
        return {k: row.get(k) for k in spec["keys"]}
    cells = []
    for idx in spec["idx"]:
        cells.append(row[idx] if isinstance(row, (list, tuple)) and len(row) > idx else "")
    return dict(zip(spec["keys"], cells))


def filter_compare_migration_rows(
    rows: Sequence,
    view: str = "count",
    filt: str = "top",
    family: str = "",
    limit: int = 10,
    sort_by: str = "abs",
) -> dict:
    """Project Core Migrations into a smaller view with optional filters.

    *filt* ``top`` keeps the largest |Δ| count changes (default 10).
    ``regressed`` is Candidate B worse (more migrations: table Δ = A − B < 0).
    *sort_by* ``rel`` ranks by |Δ| / max(|A|,|B|,1); default ``abs``.
    """
    view = view if view in _MIG_VIEW_SPEC else "count"
    filt = filt if filt in COMPARE_MIG_FILTERS else "top"
    sort_by = "rel" if sort_by == "rel" else "abs"
    spec = _MIG_VIEW_SPEC[view]
    items = list(rows or [])
    fam = str(family or "").strip()
    if fam:
        items = [r for r in items if _mig_family(_mig_name(r)) == fam]
    if filt == "changed":
        items = [r for r in items if _mig_delta_num(r) != 0]
    elif filt == "regressed":
        items = [r for r in items if _mig_delta_num(r) < 0]
    elif filt == "top":
        items = [r for r in items if _mig_delta_num(r) != 0]

    def _sort_key(r):
        d = abs(_mig_delta_num(r))
        if sort_by == "rel":
            if isinstance(r, dict):
                base = max(abs(float(r.get("migrationsA") or 0)),
                           abs(float(r.get("migrationsB") or 0)), 1.0)
            elif isinstance(r, (list, tuple)) and len(r) > 2:
                try:
                    base = max(abs(float(r[1] or 0)), abs(float(r[2] or 0)), 1.0)
                except (TypeError, ValueError):
                    base = 1.0
            else:
                base = 1.0
            return (-d / base, _mig_name(r).lower())
        return (-d, _mig_name(r).lower())

    items.sort(key=_sort_key)
    if filt == "top":
        items = items[:max(1, int(limit or 10))]
    objects = [_mig_project(r, spec) for r in items]
    projected = [[obj.get(k) for k in spec["keys"]] for obj in objects]
    return {
        "view": view,
        "filter": filt,
        "sort_by": sort_by,
        "headers": list(spec["headers"]),
        "rows": projected,
        "objects": objects,
        "families": compare_migration_families(rows),
        "shown": len(projected),
        "total": len(rows or []),
    }


def compare_row_delta_status(label: str, delta: Any, metric: str = "") -> Optional[str]:
    """Improved / Regressed / Changed for a table Δ cell, or None if blank/zero."""
    parsed = parse_signed_delta(delta)
    if parsed is None:
        return None
    signed, _kind = parsed
    if signed == 0:
        return None
    pol = _compare_metric_polarity(label, metric)
    if pol is None and metric:
        pol = _compare_metric_polarity(metric)
    if pol is None:
        return "Changed"
    return _compare_status(pol, signed)


def compare_directional_delta(
    label: str, delta: Any, metric: str = "", a_text: Any = None,
) -> Optional[dict]:
    """Direction-aware "Change (A -> B)" cell for the redesigned detail tables.

    The stored delta is ``A - B``; the reader sees the Candidate-vs-Baseline
    change (``B - A``) plus an explicit arrow + word so the table never relies on
    colour or on the reader doing the arithmetic.  Returns ``None`` when there is
    no parseable, non-zero change; otherwise a dict with keys ``signed``, ``pct``
    (or None), ``status``, ``arrow`` ('u25b2'/'u25bc'/'u2022'), ``word``
    ('worse'/'better'/'flat') and ``text`` (e.g. ``"+80 us  +38%  worse"``).
    """
    parsed = parse_signed_delta(delta)
    if parsed is None or parsed[0] == 0:
        return None
    signed, _kind = parsed
    pol = _compare_metric_polarity(label, metric)
    if pol is None and metric:
        pol = _compare_metric_polarity(metric)
    status = _compare_status(pol, signed) if pol is not None else "Changed"
    arrow = {"Regressed": "▲", "Improved": "▼"}.get(status, "•")
    word = {"Regressed": "worse", "Improved": "better"}.get(status, "flat")
    cand_text = _flip_delta_text(delta)
    a_mag = _cell_magnitude(a_text) if a_text is not None else None
    pct: Optional[float] = None
    head = cand_text
    if a_mag and a_mag > 0:
        pct = (-signed) * 100.0 / a_mag
        head = f"{cand_text} · {'+' if pct >= 0 else '−'}{abs(pct):.1f}%"
    return {
        "signed": signed,
        "pct": pct,
        "status": status,
        "arrow": arrow,
        "word": word,
        "text": f"{head} {arrow} {word}",
    }


def compare_dumbbell_rows(rows: Any, **opts: Any) -> List[dict]:
    """Rows for a per-task "dumbbell" plot (Baseline dot, Candidate dot,
    connector) - the visual-first view for the redesigned detail tabs.

    ``a_key`` / ``b_key`` (default 'a' / 'b'), ``a_idx`` / ``b_idx`` (default
    1 / 2), ``label_key`` (default 'name'), ``limit`` (default 12, sorted by
    ``|B - A|``).  Returns ``[{label, a_val, b_val, a_pct, b_pct, better}]``
    where ``*_pct`` is 0..100 of the shared max and ``better`` is ``B < A``.
    """
    a_key = opts.get("a_key", "a")
    b_key = opts.get("b_key", "b")
    a_idx = int(opts.get("a_idx", 1))
    b_idx = int(opts.get("b_idx", 2))
    label_key = opts.get("label_key", "name")
    limit = max(1, int(opts.get("limit", 12) or 12))
    items: List[dict] = []
    for row in rows or []:
        if isinstance(row, dict):
            label = str(row.get(label_key) or row.get("label") or row.get("name") or "")
            a_raw = row.get(a_key)
            b_raw = row.get(b_key)
        elif isinstance(row, (list, tuple)):
            label = str(row[0] or "") if row else ""
            a_raw = row[a_idx] if len(row) > a_idx else None
            b_raw = row[b_idx] if len(row) > b_idx else None
        else:
            continue
        if not label:
            continue
        a_val = _cell_magnitude(a_raw)
        b_val = _cell_magnitude(b_raw)
        if a_val is None and b_val is None:
            continue
        items.append({"label": label, "a_val": a_val or 0.0, "b_val": b_val or 0.0})
    max_v = max([1.0] + [max(r["a_val"], r["b_val"]) for r in items])
    items.sort(key=lambda r: -abs(r["b_val"] - r["a_val"]))
    out: List[dict] = []
    for r in items[:limit]:
        out.append({
            **r,
            "a_pct": r["a_val"] / max_v * 100.0,
            "b_pct": r["b_val"] / max_v * 100.0,
            "better": r["b_val"] < r["a_val"],
        })
    return out


def compare_summary_change_bar_rows(tables: dict, limit: int = 8) -> List[dict]:
    """Compact Summary change bars (Candidate B − Baseline A) for key metrics.

    Bar length is the relative move ``Δ / max(|A|, |B|, |Δ|)`` (same basis as
    the printed ``/ ±N%``), so mixed units stay comparable and the label matches
    the geometry. Absolute flipped Δ is still shown beside the %.
    """
    lim = max(1, min(16, int(limit or 8)))
    out: List[dict] = []
    for row in (tables or {}).get("summary") or []:
        if isinstance(row, dict):
            label = str(row.get("label") or "")
            delta = row.get("delta")
            a_raw = row.get("a")
            b_raw = row.get("b")
        elif isinstance(row, (list, tuple)) and len(row) >= 4:
            label = str(row[0] or "")
            a_raw = row[1]
            b_raw = row[2]
            delta = row[3]
        else:
            continue
        low = label.lower()
        if low.startswith("tick ") or low in ("tasks", "segments", "sti events"):
            continue
        parsed = parse_signed_delta(delta)
        if parsed is None:
            continue
        signed, kind = parsed
        if signed == 0:
            continue
        a_mag = _cell_magnitude(a_raw)
        b_mag = _cell_magnitude(b_raw)
        # signed is not 0 here, and a rate can be far below 1.
        base = max(abs(a_mag or 0.0), abs(b_mag or 0.0), abs(signed))
        cand = -signed / base
        rel_pct = 100.0 * cand
        status = compare_row_delta_status(label, delta) or "Changed"
        abs_txt = _flip_delta_text(delta)
        out.append({
            "label": label,
            "signed": signed,
            "cand": cand,
            "rel_pct": rel_pct,
            "kind": kind,
            "family": compare_delta_scale_family(delta),
            "status": status,
            "delta": str(delta),
            "change": f"{abs_txt} / {rel_pct:+.1f}%",
        })
    out.sort(key=lambda r: -abs(float(r.get("cand") or 0)))
    return out[:lim]


def compare_summary_change_bars_svg(rows: Sequence[dict], width: int = 640) -> str:
    """Compact diverging bars for Summary metric changes.

    Rows carry relative ``cand`` and a change label that includes the matching
    ``%``. Axis ends state direction (B lower / B higher); bars use the shared
    blue series colours by sign.
    """
    return compare_p99_delta_chart_svg(
        rows,
        width=width,
        title="Summary changes",
        axis=("B lower", "B higher"),
        tint_axis=False,
        subtitle="Candidate B − Baseline A · bar = % of max(A, B)",
        change_w=132,
    )


def compare_migration_heatmap_rows(rows: Sequence, limit: int = 16) -> List[dict]:
    """Task migration Δ cells for a compact heatmap (largest |Δ| first)."""
    lim = max(1, min(40, int(limit or 16)))
    items = [r for r in (rows or []) if _mig_delta_num(r) != 0]
    items.sort(key=lambda r: (-abs(_mig_delta_num(r)), _mig_name(r).lower()))
    out: List[dict] = []
    for r in items[:lim]:
        d = _mig_delta_num(r)
        if isinstance(r, dict):
            a_v = float(r.get("migrationsA") or 0)
            b_v = float(r.get("migrationsB") or 0)
        else:
            a_v = float(r[1] or 0) if isinstance(r, (list, tuple)) and len(r) > 1 else 0.0
            b_v = float(r[2] or 0) if isinstance(r, (list, tuple)) and len(r) > 2 else 0.0
        out.append({
            "label": _mig_name(r),
            "a": a_v,
            "b": b_v,
            "delta": d,
            "status": "Regressed" if d < 0 else ("Improved" if d > 0 else "Changed"),
        })
    return out


def _paired_bar_items(
    rows: Sequence,
    *,
    a_idx: int = 1,
    b_idx: int = 2,
    label_key: str = "name",
    a_key: str = "a",
    b_key: str = "b",
    limit: int = 10,
    sort_by_delta: bool = False,
) -> List[dict]:
    """``[{label, a, b}]`` from compare table rows (dicts or sequences)."""
    items: List[dict] = []
    for row in rows or []:
        if isinstance(row, dict):
            label = str(row.get(label_key) or row.get("label")
                        or row.get("core") or row.get("name") or "")
            a_raw = row.get(a_key)
            b_raw = row.get(b_key)
        elif isinstance(row, (list, tuple)):
            label = str(row[0] or "") if row else ""
            a_raw = row[a_idx] if len(row) > a_idx else None
            b_raw = row[b_idx] if len(row) > b_idx else None
        else:
            continue
        if not label:
            continue
        a_val = _cell_magnitude(a_raw)
        b_val = _cell_magnitude(b_raw)
        if a_val is None and b_val is None:
            continue
        items.append({"label": label, "a": a_val or 0.0, "b": b_val or 0.0})
    items.sort(key=lambda r: (-(abs(r["b"] - r["a"]) if sort_by_delta else max(r["a"], r["b"])), r["label"]))
    return items[:max(1, int(limit or 10))]


def compare_paired_bars_html(
    rows: Sequence,
    *,
    title: str,
    subtitle: str = "",
    digits: int = 1,
    time_scale: str = "",
    **opts,
) -> str:
    """Paired A/B bars for one compare table: Baseline A above Candidate B on a
    single shared scale, so the pair can be read without doing arithmetic.
    Reuses the report bar geometry (``--std-bar-*``) and series colours.
    *time_scale*: the values are times in this unit."""
    items = _paired_bar_items(rows, **opts)
    if not items:
        return ""

    def _value(val: float) -> str:
        return _format_time_trim(val, time_scale) if time_scale else f"{val:,.{digits}f}"
    peak = max([1e-9] + [max(r["a"], r["b"]) for r in items])
    parts = [
        '<div class="compare-visual"><div class="compare-visual-head"><div>',
        f'<div class="compare-visual-title">{html.escape(str(title))}</div>',
    ]
    if subtitle:
        parts.append(
            f'<div class="compare-visual-sub">{html.escape(str(subtitle))}</div>')
    parts.append(
        '</div><div class="compare-legend">'
        '<span class="compare-legend-item"><i class="legend-swatch a"></i>Baseline A</span>'
        '<span class="compare-legend-item"><i class="legend-swatch b"></i>Candidate B</span>'
        '</div></div><div class="paired-bars">'
    )
    for r in items:
        lab = html.escape(str(r["label"]))
        tip = f'{lab}: A {_value(r["a"])} \u00b7 B {_value(r["b"])}'
        parts.append(
            f'<div class="paired-row" title="{tip}">'
            f'<div class="paired-label">{lab}</div>'
            '<div class="paired-pair">'
        )
        for tag, val in (("a", r["a"]), ("b", r["b"])):
            pct = max(0.0, min(100.0, 100.0 * val / peak))
            parts.append(
                f'<div class="paired-line"><span class="paired-tag {tag}">{tag.upper()}</span>'
                f'<span class="paired-track"><span class="paired-fill {tag}" '
                f'style="--w:{pct:.1f}%"></span></span>'
                f'<span class="paired-value">{_value(val)}</span></div>'
            )
        parts.append("</div></div>")
    parts.append("</div></div>")
    return "".join(parts)


def compare_migration_delta_html(rows: Sequence, limit: int = 12) -> str:
    """Diverging migration-Δ bars around a zero line, replacing the Δ heatmap
    SVG. Both directions stay in the quantitative blue family: a large delta is
    a measurement, not a verdict."""
    items = [r for r in (compare_migration_heatmap_rows(rows, limit) or [])
             if isinstance(r, dict)]
    if not items:
        return ""
    minus = "\u2212"
    peak = max([1.0] + [abs(float(r.get("delta") or 0)) for r in items])
    parts = [
        '<div class="compare-visual migration-delta-unified">'
        '<div class="compare-visual-head"><div>'
        '<div class="compare-visual-title">Migration \u0394 heatmap</div>'
        '<div class="compare-visual-sub">\u0394 = A ' + minus + ' B. Negative and positive '
        'deltas use the same quantitative blue family as the rest of the report.'
        '</div></div>'
        '<div class="compare-legend migration-delta-legend">'
        '<span class="compare-legend-item"><i class="legend-swatch delta-minus"></i>'
        'Negative \u0394</span>'
        '<span class="compare-legend-item"><i class="legend-swatch delta-plus"></i>'
        'Positive \u0394</span>'
        '</div></div><div class="delta-bars">'
    ]
    placeholder = '<span class="delta-track-placeholder"></span>'
    for r in items:
        lab = html.escape(str(r.get("label") or ""))
        d = float(r.get("delta") or 0)
        pct = max(0.0, min(100.0, 100.0 * abs(d) / peak))
        if d < 0:
            visual = (f'<span class="delta-track left"><span class="delta-fill minus" '
                      f'style="--w:{pct:.1f}%"></span></span>{placeholder}')
        elif d > 0:
            visual = (f'{placeholder}<span class="delta-track right">'
                      f'<span class="delta-fill plus" style="--w:{pct:.1f}%"></span></span>')
        else:
            visual = placeholder + placeholder
        sign = minus if d < 0 else ""
        parts.append(
            f'<div class="delta-row" title="{lab}: \u0394 {sign}{abs(int(round(d))):,}">'
            f'<div class="delta-label">{lab}</div>'
            f'<div class="delta-visual"><span class="delta-zero"></span>{visual}</div>'
            f'<div class="delta-value">{sign}{abs(int(round(d))):,}</div></div>'
        )
    parts.append("</div></div>")
    return "".join(parts)


def prepare_ux_events(trace: Any) -> List[dict]:
    """Walk slices once and store the full-trace harvest on *trace*."""
    cached = _ux_events_cache(trace)
    if cached is not None:
        return cached
    events = _harvest_ux_events_from_segments(trace, None, None)
    try:
        trace.ux_events_full = events
    except Exception:
        pass
    try:
        trace.uxEventsFull = events
    except Exception:
        pass
    return events


def _ux_events_cache(trace: Any) -> Optional[List[dict]]:
    if trace is None:
        return None
    cached = getattr(trace, "ux_events_full", None)
    if cached is None:
        cached = getattr(trace, "uxEventsFull", None)
    return cached if isinstance(cached, list) else None


def _filter_cached_ux_events(
    events: Sequence[dict], lo: int, hi: int, trace: Any = None,
) -> List[dict]:
    """Apply the same in-range rules as a scoped harvest walk.

    An off-CPU gap counts if the slices before and after it are complete, as in
    Off-CPU Gap and Preemption Chain; *trace* tells the slices that the range cuts.
    """
    smap = getattr(trace, "seg_map_by_merge_key", None)
    if smap is None:
        smap = getattr(trace, "segByMergeKey", None) or {}
    cut_ends = set()
    cut_starts = set()
    for mk, segs in smap.items():
        for seg in segs:
            if seg.start < lo <= seg.end:
                cut_ends.add((str(mk), int(seg.end)))
            if seg.start <= hi < seg.end:
                cut_starts.add((str(mk), int(seg.start)))
    out: List[dict] = []
    for ev in events or []:
        if not isinstance(ev, dict):
            continue
        kind = str(ev.get("kind") or "")
        start = int(ev.get("start") or 0)
        stop = int(ev.get("stop") or start)
        if kind == "migration":
            if lo <= start <= hi:
                out.append(ev)
        elif kind == "inter":
            jump = int(ev.get("jump_ns") or stop)
            if start >= lo and lo <= jump <= hi:
                out.append(ev)
        elif start >= lo and stop <= hi:
            mk = ev.get("mk")
            if kind == "block" and ((mk, start) in cut_ends or (mk, stop) in cut_starts):
                continue
            out.append(ev)
    return out


def harvest_ux_events(trace: Any, lo: Optional[int] = None, hi: Optional[int] = None) -> List[dict]:
    """Collect exec / block / inter / migration episodes from a loaded trace."""
    cached = _ux_events_cache(trace)
    if cached is None and hasattr(trace, "ux_events_full"):
        cached = prepare_ux_events(trace)
    if cached is not None:
        if lo is None or hi is None:
            return cached
        return _filter_cached_ux_events(cached, int(lo), int(hi), trace)
    return _harvest_ux_events_from_segments(trace, lo, hi)


def _harvest_ux_events_from_segments(
    trace: Any, lo: Optional[int], hi: Optional[int],
) -> List[dict]:
    """Walk segment maps. Used to build the load-time cache."""
    events: List[dict] = []
    if trace is None:
        return events
    smap = getattr(trace, "seg_map_by_merge_key", None)
    if smap is None:
        smap = getattr(trace, "segByMergeKey", None)
    if smap is None:
        return events
    items = smap.items() if hasattr(smap, "items") else []
    repr_map = getattr(trace, "task_repr", None)
    if repr_map is None:
        repr_map = getattr(trace, "taskRepr", None) or {}
    open_at_end = getattr(trace, "open_at_end_tasks", None)
    if open_at_end is None:
        open_at_end = getattr(trace, "openAtEndTasks", None)
    open_at_end = open_at_end or ()
    t_max = getattr(trace, "time_max", None)
    if t_max is None:
        t_max = getattr(trace, "timeMax", None)
    for mk, segs in items:
        raw = _map_get(repr_map, mk, mk)
        _, _, tname = _parse_task_name(str(raw))
        if _is_idle_task_name(tname) or tname == "TICK":
            continue
        name = _task_display_name(str(raw))
        ordered = _ordered_segs(segs)
        if not ordered:
            continue
        for seg in ordered:
            start = int(getattr(seg, "start", 0) or 0)
            end = int(getattr(seg, "end", 0) or 0)
            dur = end - start
            if dur <= 0:
                continue
            if lo is not None and hi is not None and not _seg_fully_in_range(seg, lo, hi):
                continue
            if open_at_end and end == t_max and getattr(seg, "task", None) in open_at_end:
                continue
            events.append(_event(
                "exec", name, str(mk), start, end, dur, start, getattr(seg, "core", ""),
            ))
        for i in range(1, len(ordered)):
            prev, nxt = ordered[i - 1], ordered[i]
            if lo is not None and hi is not None:
                if not (_seg_fully_in_range(prev, lo, hi) and _seg_fully_in_range(nxt, lo, hi)):
                    continue
            gap = int(nxt.start) - int(prev.end)
            if gap > 0:
                block = _event(
                    "block", name, str(mk), int(prev.end), int(nxt.start), gap,
                    int(nxt.start), getattr(nxt, "core", ""),
                )
                # Preemptors ran on the core the task left.
                block["prev_core"] = str(getattr(prev, "core", "") or "")
                events.append(block)
            arr = int(nxt.start) - int(prev.start)
            if arr > 0:
                if lo is not None and hi is not None and (
                        int(nxt.start) < lo or int(nxt.start) > hi):
                    continue
                events.append(_event(
                    "inter", name, str(mk), int(prev.start), int(nxt.start), arr,
                    int(nxt.start), getattr(nxt, "core", ""),
                ))
    for ev in getattr(trace, "migrations", None) or []:
        if isinstance(ev, dict):
            ns = int(ev.get("ns") or 0)
            mk = str(ev.get("mergeKey") or ev.get("merge_key") or "")
            gap = int(ev.get("gapNs") or ev.get("gap_ns") or 0)
        else:
            ns = int(getattr(ev, "ns", 0) or 0)
            mk = str(
                getattr(ev, "merge_key", None)
                or getattr(ev, "mergeKey", None)
                or ""
            )
            gap = int(
                getattr(ev, "gap_ns", None)
                or getattr(ev, "gapNs", None)
                or 0
            )
        if lo is not None and hi is not None and (ns < lo or ns > hi):
            continue
        raw = _map_get(repr_map, mk, mk)
        _, _, tname = _parse_task_name(str(raw))
        if _is_idle_task_name(tname) or tname == "TICK":
            continue
        events.append(_event(
            "migration", _task_display_name(str(raw)), mk, ns, ns + max(gap, 1),
            max(gap, 1), ns, "",
        ))
    return events


def harvest_cpu_slices(
    trace: Any, lo: Optional[int] = None, hi: Optional[int] = None,
    events: Optional[Sequence[dict]] = None,
) -> List[dict]:
    """Exec slices for time accounting, clipped to the range.

    ``harvest_ux_events`` (*events*, if at hand) keeps complete slices only, as
    duration samples need it. CPU time also counts the slices that the range
    cuts and the ones still running at trace end.
    """
    if lo is None or hi is None:
        lo = hi = None
    if events is None:
        events = harvest_ux_events(trace, lo, hi)
    whole = [e for e in events or [] if isinstance(e, dict) and e.get("kind") == "exec"]
    if lo is None and not getattr(trace, "open_at_end_tasks", None):
        return whole
    smap = getattr(trace, "seg_map_by_merge_key", None) or {}
    repr_map = getattr(trace, "task_repr", None) or {}
    first: List[dict] = []
    last: List[dict] = []
    for mk, segs in smap.items():
        raw = str(_map_get(repr_map, mk, mk))
        _, _, tname = _parse_task_name(raw)
        if _is_idle_task_name(tname) or tname == "TICK":
            continue
        name = _task_display_name(raw)
        for seg in segs:
            start, stop = int(seg.start), int(seg.end)
            if lo is not None:
                if stop <= lo or start >= hi:
                    continue
                complete = start >= lo and stop <= hi
            else:
                complete = True
            if stop <= start or (complete and not _seg_open_at_end(seg, trace)):
                continue
            a = start if lo is None else max(start, lo)
            b = stop if hi is None else min(stop, hi)
            (first if a > start else last).append(_event(
                "exec", name, str(mk), a, b, b - a, a, getattr(seg, "core", "")))
    return first + whole + last


def _event(kind, task, mk, start, stop, duration, jump_ns, core) -> dict:
    return {
        "kind": kind,
        "task": task,
        "mk": mk,
        "start": int(start),
        "stop": int(stop),
        "duration": int(duration),
        "jump_ns": int(jump_ns),
        "core": str(core or ""),
        "section": KIND_SECTION.get(kind, "exec"),
        "reason": "",
    }


def _ordered_segs(segs) -> list:
    if segs is None:
        return []
    try:
        rows = list(segs)
    except TypeError:
        return []
    rows = [s for s in rows if hasattr(s, "start")]
    for i in range(1, len(rows)):
        if int(rows[i].start) < int(rows[i - 1].start):
            rows.sort(key=lambda s: int(s.start))
            break
    return rows


def _map_get(mapping, key, default):
    if mapping is None:
        return default
    getter = getattr(mapping, "get", None)
    if callable(getter):
        return getter(key, default)
    try:
        return mapping[key]
    except Exception:
        return default


def _event_matches_task(ev: dict, task: str) -> bool:
    t = str(task or "").strip().lower()
    if not t:
        return False
    return t in (
        str(ev.get("task") or "").strip().lower(),
        str(ev.get("mk") or "").strip().lower(),
    ) or t in str(ev.get("task") or "").lower()


def _migration_bursts(
    events: Sequence[dict], window_ns: int = BURST_WINDOW_NS, time_scale: str = "ns",
) -> List[dict]:
    window = _from_ns(window_ns, time_scale)
    by_mk: Dict[str, List[dict]] = {}
    for ev in events:
        if ev.get("kind") != "migration":
            continue
        by_mk.setdefault(str(ev.get("mk") or ev.get("task") or ""), []).append(ev)
    out: List[dict] = []
    for _mk, group in by_mk.items():
        group = sorted(group, key=lambda e: float(e.get("start") or 0))
        if len(group) < 3:
            continue
        i = 0
        while i < len(group):
            j = i
            while j + 1 < len(group) and (
                    float(group[j + 1].get("start") or 0)
                    - float(group[i].get("start") or 0) <= window):
                j += 1
            count = j - i + 1
            if count >= 3:
                first, last = group[i], group[j]
                item = dict(last)
                item["start"] = int(first.get("start") or 0)
                item["stop"] = int(last.get("stop") or last.get("start") or 0)
                item["duration"] = max(
                    int(item["stop"]) - int(item["start"]), count)
                item["reason"] = format_burst_reason(count, "migration", window_ns)
                out.append(item)
                i = j + 1
            else:
                i += 1
    return out


def _row_label_delta(row, name_key, delta_key, name_idx, delta_idx):
    if isinstance(row, dict):
        return str(row.get(name_key) or row.get("label") or ""), row.get(delta_key)
    if isinstance(row, (list, tuple)) and len(row) > max(name_idx, delta_idx):
        return str(row[name_idx] or ""), row[delta_idx]
    return "", None


def _row_cells(row, name_key, delta_key, name_idx, delta_idx,
               a_key: str = "a", b_key: str = "b", a_idx: int = 1, b_idx: int = 2):
    label, delta = _row_label_delta(row, name_key, delta_key, name_idx, delta_idx)
    a_val = b_val = None
    if isinstance(row, dict):
        a_val = row.get(a_key)
        if a_val is None:
            a_val = row.get("a")
        b_val = row.get(b_key)
        if b_val is None:
            b_val = row.get("b")
    elif isinstance(row, (list, tuple)):
        if len(row) > a_idx:
            a_val = row[a_idx]
        if len(row) > b_idx:
            b_val = row[b_idx]
    return label, delta, a_val, b_val


def _skip_summary_label(label: str) -> bool:
    low = label.lower()
    return "load balance" in low or "tick health" in low or "tick mode" in low


def analyze_task_periods(events: Sequence[dict], min_gaps: int = 3) -> List[dict]:
    """Per-task period / jitter from inter-arrival episodes (p50 = expected)."""
    need = max(2, int(min_gaps or 3))
    by_mk: Dict[str, List[dict]] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "inter":
            continue
        mk = str(ev.get("mk") or ev.get("task") or "")
        if not mk:
            continue
        by_mk.setdefault(mk, []).append(ev)
    rows: List[dict] = []
    for mk, group in by_mk.items():
        group = sorted(group, key=lambda e: float(e.get("start") or 0))
        gaps = [int(e.get("duration") or 0) for e in group if int(e.get("duration") or 0) > 0]
        if len(gaps) < need:
            continue
        ordered = sorted(gaps)
        n = len(ordered)
        mean = sum(ordered) / n
        expected = ordered[percentile_index(n, 0.50)]
        if expected <= 0:
            expected = int(round(mean)) or 1
        p95 = ordered[percentile_index(n, 0.95)]
        p99 = ordered[percentile_index(n, 0.99)]
        min_g, max_g = ordered[0], ordered[-1]
        var = sum((g - mean) ** 2 for g in ordered) / n
        std = math.sqrt(var)
        cv = (std / mean) if mean else 0.0
        rms = math.sqrt(sum((g - expected) ** 2 for g in ordered) / n)
        missed = sum(1 for g in ordered if g > expected * PERIOD_MISS_RATIO)
        extra = sum(1 for g in ordered if g < expected * PERIOD_EXTRA_RATIO)
        burst = sum(1 for g in ordered if g < expected * PERIOD_BURST_RATIO)

        def _ev_for(target: int) -> dict:
            for e in group:
                if int(e.get("duration") or 0) == target:
                    return dict(e)
            return dict(group[0])

        worst = max(group, key=lambda e: int(e.get("duration") or 0))
        miss_ev = None
        for e in group:
            if int(e.get("duration") or 0) > expected * PERIOD_MISS_RATIO:
                if miss_ev is None or int(e.get("duration") or 0) > int(miss_ev.get("duration") or 0):
                    miss_ev = e
        rows.append({
            "task": group[0].get("task") or mk,
            "mk": mk,
            "n": n,
            "expected_ns": int(expected),
            "min_ns": min_g,
            "avg_ns": int(round(mean)),
            "max_ns": max_g,
            "p50_ns": int(expected),
            "p95_ns": p95,
            "p99_ns": p99,
            "jitter_ns": max_g - min_g,
            "rms_ns": int(round(rms)),
            "cv": round(cv, 4),
            "missed": missed,
            "extra": extra,
            "burst": burst,
            "min_ev": _ev_for(min_g),
            "max_ev": _ev_for(max_g),
            "p50_ev": _ev_for(int(expected)),
            "p95_ev": _ev_for(p95),
            "p99_ev": _ev_for(p99),
            "worst_ev": dict(worst),
            "miss_ev": dict(miss_ev) if miss_ev else dict(worst),
            "samples": gaps,
            "spark": sparkline(gaps),
            "section": "period",
        })
    rows.sort(key=lambda r: (-int(r.get("missed") or 0), -float(r.get("cv") or 0),
                             str(r.get("task") or "")))
    return rows


def task_core_matrix(
    events: Sequence[dict],
    cores: Optional[Sequence[str]] = None,
    span_ns: int = 0,
    limit: int = 40,
) -> dict:
    """Per-task execution time on each core (percent of scoped span)."""
    core_list = [str(c) for c in (cores or []) if c]
    by_mk: Dict[str, dict] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "exec":
            continue
        mk = str(ev.get("mk") or ev.get("task") or "")
        core = str(ev.get("core") or "")
        dur = int(ev.get("duration") or 0)
        if not mk or not core or dur <= 0:
            continue
        if core not in core_list:
            core_list.append(core)
        rec = by_mk.setdefault(mk, {
            "task": ev.get("task") or mk, "mk": mk, "ns": {}, "first": {},
        })
        rec["ns"][core] = rec["ns"].get(core, 0) + dur
        if core not in rec["first"]:
            rec["first"][core] = ev
    span = max(1, int(span_ns or 0))
    lim = max(1, min(80, int(limit or 40)))
    rows: List[dict] = []
    for mk, rec in by_mk.items():
        total = sum(rec["ns"].values())
        if total <= 0:
            continue
        cells = {}
        for c in core_list:
            ns = int(rec["ns"].get(c, 0))
            ev = rec["first"].get(c)
            cells[c] = {
                "ns": ns,
                "pct_span": 100.0 * ns / span,
                "pct_task": 100.0 * ns / total,
                "start": int(ev.get("start") or 0) if ev else 0,
                "stop": int(ev.get("stop") or 0) if ev else 0,
                "jump_ns": int((ev or {}).get("jump_ns") or (ev or {}).get("start") or 0),
            }
        rows.append({
            "task": rec["task"], "mk": mk, "total_ns": total,
            "cells": cells, "section": "task_core",
        })
    rows.sort(key=lambda r: (-int(r["total_ns"]), str(r.get("task") or "")))
    return {"cores": core_list, "rows": rows[:lim], "span_ns": span}


def harvest_mutex_holds(
    trace: Any, lo: Optional[int] = None, hi: Optional[int] = None,
) -> List[dict]:
    """Mutex hold episodes from desktop ``sync_objects`` or web ``syncObjects``."""
    objs = getattr(trace, "sync_objects", None)
    if objs is None:
        objs = getattr(trace, "syncObjects", None)
    if objs is None:
        return []
    values = objs.values() if hasattr(objs, "values") else []
    out: List[dict] = []
    for obj in values:
        if not isinstance(obj, dict):
            continue
        if str(obj.get("kind") or "").lower() != "mutex":
            continue
        key = str(obj.get("key") or "")
        for h in obj.get("holds") or []:
            if not isinstance(h, dict):
                continue
            start = int(h.get("start_ns") or h.get("startNs") or 0)
            stop = int(h.get("stop_ns") or h.get("stopNs") or 0)
            if stop <= start:
                continue
            if lo is not None and hi is not None and (stop < lo or start > hi):
                continue
            out.append({
                "object": key,
                "holder": str(h.get("holder_label") or h.get("holderLabel") or ""),
                "holder_mk": str(h.get("holder_mk") or h.get("holderMk") or ""),
                "start": start,
                "stop": stop,
                "duration": stop - start,
            })
    return out


def pair_mutex_waits(
    holds: Sequence[dict], slack_ns: int = MUTEX_HANDOFF_SLACK_NS,
    time_scale: str = "ns",
) -> List[dict]:
    """Heuristic: the next distinct acquirer of a mutex waited out the prior hold.

    *slack_ns* is real time; the holds are in *time_scale* units.
    """
    by_obj: Dict[str, List[dict]] = {}
    for h in holds or []:
        if isinstance(h, dict):
            by_obj.setdefault(str(h.get("object") or ""), []).append(h)
    slack = _from_ns(max(0, int(slack_ns or 0)), time_scale)
    waits: List[dict] = []
    for obj, group in by_obj.items():
        group = sorted(group, key=lambda x: int(x.get("start") or 0))
        for i in range(1, len(group)):
            prev, nxt = group[i - 1], group[i]
            o_mk = str(prev.get("holder_mk") or "")
            w_mk = str(nxt.get("holder_mk") or "")
            if not o_mk or not w_mk or o_mk == w_mk:
                continue
            gap = int(nxt.get("start") or 0) - int(prev.get("stop") or 0)
            if gap < -1 or gap > slack:
                continue
            start = int(prev.get("start") or 0)
            stop = int(prev.get("stop") or 0)
            waits.append({
                "waiter": str(nxt.get("holder") or w_mk),
                "waiter_mk": w_mk,
                "owner": str(prev.get("holder") or o_mk),
                "owner_mk": o_mk,
                "object": obj,
                "start": start,
                "stop": stop,
                "duration": max(1, stop - start),
                "jump_ns": start,
                "section": "wait_owner",
            })
    return waits


def mutex_waits_in_range(
    trace: Any, lo: Optional[int] = None, hi: Optional[int] = None,
) -> List[dict]:
    """Mutex waits of *trace*, cut to the range.

    The holds are paired before the cut, so that a wait whose handoff is
    outside the range counts with its part inside.
    """
    waits = pair_mutex_waits(
        harvest_mutex_holds(trace), time_scale=getattr(trace, "time_scale", None) or "ns")
    if lo is None or hi is None:
        return waits
    out: List[dict] = []
    for w in waits:
        start, stop = max(w["start"], lo), min(w["stop"], hi)
        if stop > start:
            out.append({**w, "start": start, "stop": stop,
                        "duration": stop - start, "jump_ns": start})
    return out


def waiter_owner_matrix(waits: Sequence[dict], limit: int = 16) -> dict:
    """Aggregate waiter×owner wait time; keep the busiest tasks."""
    totals: Dict[Tuple[str, str], dict] = {}
    names: Dict[str, str] = {}
    for w in waits or []:
        if not isinstance(w, dict):
            continue
        wk = str(w.get("waiter_mk") or "")
        ok = str(w.get("owner_mk") or "")
        if not wk or not ok:
            continue
        rec = totals.setdefault((wk, ok), {"ns": 0, "count": 0, "worst": w})
        rec["ns"] += int(w.get("duration") or 0)
        rec["count"] += 1
        if int(w.get("duration") or 0) > int(rec["worst"].get("duration") or 0):
            rec["worst"] = w
        names[wk] = str(w.get("waiter") or wk)
        names[ok] = str(w.get("owner") or ok)
    invol: Dict[str, int] = {}
    for (wk, ok), rec in totals.items():
        invol[wk] = invol.get(wk, 0) + rec["ns"]
        invol[ok] = invol.get(ok, 0) + rec["ns"]
    lim = max(2, min(24, int(limit or 16)))
    tasks = sorted(invol, key=lambda mk: (-invol[mk], names.get(mk, mk)))[:lim]
    cells: Dict[str, dict] = {}
    for (wk, ok), rec in totals.items():
        if wk not in tasks or ok not in tasks:
            continue
        worst = rec["worst"]
        cells[f"{wk}|{ok}"] = {
            "ns": rec["ns"],
            "count": rec["count"],
            "start": int(worst.get("start") or 0),
            "stop": int(worst.get("stop") or 0),
            "jump_ns": int(worst.get("jump_ns") or worst.get("start") or 0),
            "waiter": names.get(wk, wk),
            "owner": names.get(ok, ok),
            "waiter_mk": wk,
            "owner_mk": ok,
            "section": "wait_owner",
        }
    return {
        "tasks": [{"mk": mk, "task": names.get(mk, mk)} for mk in tasks],
        "cells": cells,
    }


def health_inputs_from_events(
    events: Sequence[dict],
    span_ns: int = 0,
    deadline_mks: Optional[Iterable[str]] = None,
    cpu_slices: Optional[Sequence[dict]] = None,
) -> List[dict]:
    """Fold harvested episodes into the inputs ``task_health_scores`` expects.

    *cpu_slices* (``harvest_cpu_slices``) are for the CPU share; without them it
    comes from the complete slices in *events*.
    """
    by_mk: Dict[str, dict] = {}

    def _record(ev: dict) -> Optional[dict]:
        mk = str(ev.get("mk") or ev.get("task") or "")
        if not mk:
            return None
        return by_mk.setdefault(mk, {
            "task": ev.get("task") or mk, "mk": mk,
            "exec": [], "block": [], "inter": [], "mig": 0, "cpu_ns": 0,
        })

    for ev in events or []:
        if not isinstance(ev, dict):
            continue
        rec = _record(ev)
        if rec is None:
            continue
        kind = ev.get("kind")
        dur = int(ev.get("duration") or 0)
        if kind == "exec" and dur > 0:
            rec["exec"].append(dur)
            if cpu_slices is None:
                rec["cpu_ns"] += dur
        elif kind == "block" and dur > 0:
            rec["block"].append(dur)
        elif kind == "inter" and dur > 0:
            rec["inter"].append(dur)
        elif kind == "migration":
            rec["mig"] += 1
    for ev in cpu_slices or []:
        rec = _record(ev)
        if rec is not None:
            rec["cpu_ns"] += int(ev.get("duration") or 0)
    span = max(1, int(span_ns or 0))
    dead = {str(x) for x in (deadline_mks or []) if x}
    out: List[dict] = []
    for mk, rec in by_mk.items():
        if not rec["exec"] and not rec["cpu_ns"]:
            continue
        e_cv, e_ratio, e_n = _sample_cv_ratio(rec["exec"])
        b_cv, b_ratio, _ = _sample_cv_ratio(rec["block"])
        p_cv, _, _ = _sample_cv_ratio(rec["inter"])
        missed = 0
        if rec["inter"]:
            ordered = sorted(rec["inter"])
            expected = ordered[percentile_index(len(ordered), 0.50)]
            if expected > 0:
                missed = sum(1 for g in ordered if g > expected * PERIOD_MISS_RATIO)
        out.append({
            "task": rec["task"],
            "mk": mk,
            "exec_cv": e_cv,
            "exec_max_avg": e_ratio,
            "exec_n": e_n,
            "block_cv": b_cv,
            "block_max_avg": b_ratio,
            "period_cv": p_cv,
            "missed": missed,
            "mig_count": rec["mig"],
            "mig_ratio": rec["mig"] / max(e_n, 1),
            "cpu_pct": 100.0 * rec["cpu_ns"] / span,
            "deadline_miss": mk in dead or str(rec["task"]) in dead,
        })
    return out


def task_health_scores(inputs: Sequence[dict]) -> List[dict]:
    """Heuristic 0–100 score from measured stats (not an AI probability)."""
    rows: List[dict] = []
    for inp in inputs or []:
        if not isinstance(inp, dict):
            continue
        bands: Dict[str, str] = {}
        pen = 0
        e_band, e_pen = _worse_band(
            _dim(float(inp.get("exec_cv") or 0), 0.5, 1.0, 10, 20),
            _dim(float(inp.get("exec_max_avg") or 0), 3.0, 8.0, 10, 20),
        )
        bands["execution"] = e_band
        pen += e_pen
        b_band, b_pen = _worse_band(
            _dim(float(inp.get("block_cv") or 0), 0.6, 1.2, 10, 20),
            _dim(float(inp.get("block_max_avg") or 0), 4.0, 10.0, 10, 20),
        )
        bands["blocking"] = b_band
        pen += b_pen
        p_band, p_pen = _dim(float(inp.get("period_cv") or 0), 0.15, 0.40, 8, 16)
        missed = int(inp.get("missed") or 0)
        if missed >= 3:
            p_band, p_pen = "fail", max(p_pen, 16)
        elif missed > 0 and p_band == "ok":
            p_band, p_pen = "warn", max(p_pen, 8)
        bands["period"] = p_band
        pen += p_pen
        m_band, m_pen = _dim(float(inp.get("mig_ratio") or 0), 0.3, 0.7, 8, 16)
        bands["migration"] = m_band
        pen += m_pen
        if inp.get("deadline_miss"):
            bands["deadline"] = "fail"
            pen += 30
        else:
            bands["deadline"] = "ok"
        c_band, c_pen = _dim(float(inp.get("cpu_pct") or 0), 80.0, 95.0, 8, 16)
        bands["cpu"] = c_band
        pen += c_pen
        score = max(0, min(100, 100 - pen))
        rows.append({
            "task": inp.get("task"),
            "mk": inp.get("mk"),
            "score": score,
            "bands": bands,
            "marks": {k: HEALTH_MARK.get(v, v) for k, v in bands.items()},
            "section": "task_health",
            "disclaimer": (
                "Heuristic score from measured statistics, not an AI probability."
            ),
        })
    rows.sort(key=lambda r: (int(r.get("score") or 0), str(r.get("task") or "")))
    return rows


def _sample_cv_ratio(samples: Sequence[int]) -> Tuple[float, float, int]:
    vals = [int(v) for v in samples if int(v or 0) > 0]
    if not vals:
        return 0.0, 0.0, 0
    n = len(vals)
    mean = sum(vals) / n
    var = sum((v - mean) ** 2 for v in vals) / n
    cv = (math.sqrt(var) / mean) if mean else 0.0
    ratio = (max(vals) / mean) if mean else 0.0
    return cv, ratio, n


def _dim(value: float, warn_at: float, fail_at: float,
         warn_pen: int, fail_pen: int) -> Tuple[str, int]:
    if value >= fail_at:
        return "fail", fail_pen
    if value >= warn_at:
        return "warn", warn_pen
    return "ok", 0


def _worse_band(a: Tuple[str, int], b: Tuple[str, int]) -> Tuple[str, int]:
    rank = {"ok": 0, "warn": 1, "fail": 2}
    pick = a if rank.get(a[0], 0) >= rank.get(b[0], 0) else b
    return pick[0], max(a[1], b[1])


def _is_isr_name(name: Any) -> bool:
    return bool(_ISR_RE.search(str(name or "")))


def _scope_reason(events: Sequence[dict], task: str, fallback: str) -> str:
    kinds = {"exec": 0, "block": 0, "inter": 0, "migration": 0}
    for e in events or []:
        k = str(e.get("kind") or "")
        if k in kinds:
            kinds[k] += 1
    bits = []
    if kinds["exec"]:
        bits.append("activation" if kinds["inter"] else "execution")
    if kinds["block"]:
        bits.append(f"{kinds['block']} preemption/wait gap"
                    + ("s" if kinds["block"] != 1 else ""))
    if kinds["migration"]:
        bits.append(f"{kinds['migration']} migration"
                    + ("s" if kinds["migration"] != 1 else ""))
    if not bits:
        return fallback
    who = f" for {task}" if task else ""
    return "Contains" + who + ": " + ", ".join(bits)


def _kind_bursts(
    events: Sequence[dict],
    kind: str,
    window_ns: int,
    min_count: int,
    label: str,
    time_scale: str = "ns",
) -> List[dict]:
    window = _from_ns(window_ns, time_scale)
    group = sorted(
        [e for e in events or [] if isinstance(e, dict) and e.get("kind") == kind],
        key=lambda e: float(e.get("start") or 0),
    )
    if len(group) < min_count:
        return []
    out: List[dict] = []
    i = 0
    while i < len(group):
        j = i
        while j + 1 < len(group) and (
                float(group[j + 1].get("start") or 0)
                - float(group[i].get("start") or 0) <= window):
            j += 1
        count = j - i + 1
        if count >= min_count:
            first, last = group[i], group[j]
            item = dict(last)
            item["start"] = int(first.get("start") or 0)
            item["stop"] = int(last.get("stop") or last.get("start") or 0)
            item["duration"] = max(int(item["stop"]) - int(item["start"]), count)
            item["reason"] = format_burst_reason(count, label, window_ns)
            out.append(item)
            i = j + 1
        else:
            i += 1
    return out


def _duration_stats(samples: Sequence[int]) -> Optional[dict]:
    ordered = sorted(int(s) for s in samples if int(s or 0) > 0)
    if not ordered:
        return None
    n = len(ordered)
    mean = sum(ordered) / n
    var = sum((v - mean) ** 2 for v in ordered) / n
    std = math.sqrt(var)
    return {
        "n": n,
        "min_ns": ordered[0],
        "avg_ns": int(round(mean)),
        "max_ns": ordered[-1],
        "p50_ns": ordered[percentile_index(n, 0.50)],
        "p90_ns": ordered[percentile_index(n, 0.90)],
        "p95_ns": ordered[percentile_index(n, 0.95)],
        "p99_ns": ordered[percentile_index(n, 0.99)],
        "p999_ns": ordered[percentile_index(n, 0.999)],
        "jitter_ns": ordered[-1] - ordered[0],
        "std_ns": int(round(std)),
        "cv": round((std / mean) if mean else 0.0, 4),
    }


def analyze_response_times(events: Sequence[dict]) -> dict:
    """Heuristic ready→completion: previous slice end to this slice end.

    First slice of a task uses execution duration only. This is not a kernel
    release/completion pair — BTF often lacks those events.
    """
    by_mk: Dict[str, List[dict]] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "exec":
            continue
        mk = str(ev.get("mk") or ev.get("task") or "")
        if mk:
            by_mk.setdefault(mk, []).append(ev)
    resp_events: List[dict] = []
    rows: List[dict] = []
    for mk, group in by_mk.items():
        group = sorted(group, key=lambda e: float(e.get("start") or 0))
        samples: List[int] = []
        task = str(group[0].get("task") or mk)
        for i, ev in enumerate(group):
            if i == 0:
                ready = int(ev.get("start") or 0)
            else:
                ready = int(group[i - 1].get("stop") or group[i - 1].get("start") or 0)
            complete = int(ev.get("stop") or ev.get("start") or 0)
            dur = max(0, complete - ready)
            if dur <= 0:
                continue
            samples.append(dur)
            item = _event(
                "response", task, mk, ready, complete, dur, ready, ev.get("core"),
            )
            item["exec_ns"] = int(ev.get("duration") or 0)
            item["wait_ns"] = max(0, dur - int(ev.get("duration") or 0))
            resp_events.append(item)
        stats = _duration_stats(samples)
        if not stats:
            continue
        slice_evs = resp_events[-len(samples):]
        worst = max(slice_evs, key=lambda e: int(e.get("duration") or 0))

        def _ev_for(target: int) -> dict:
            for e in slice_evs:
                if int(e.get("duration") or 0) == int(target):
                    return dict(e)
            return dict(worst)

        row = dict(stats)
        row.update({
            "task": task, "mk": mk, "section": "response",
            "worst_ev": dict(worst),
            "min_ev": _ev_for(stats["min_ns"]),
            "max_ev": _ev_for(stats["max_ns"]),
            "p50_ev": _ev_for(stats["p50_ns"]),
            "p90_ev": _ev_for(stats["p90_ns"]),
            "p95_ev": _ev_for(stats["p95_ns"]),
            "p99_ev": _ev_for(stats["p99_ns"]),
            "p999_ev": _ev_for(stats["p999_ns"]),
            "disclaimer": (
                "Heuristic ready→completion from adjacent slices, not an "
                "explicit BTF release/completion pair."
            ),
        })
        rows.append(row)
    rows.sort(key=lambda r: (-int(r.get("p99_ns") or 0), str(r.get("task") or "")))
    return {"rows": rows, "events": resp_events}


def _index_execs(events: Sequence[dict]) -> Dict[str, Tuple[List[dict], List[int]]]:
    """Same-core exec slices, start-sorted, for O(log n + overlaps) window scans."""
    by_core: Dict[str, List[dict]] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "exec":
            continue
        core = str(ev.get("core") or "")
        if core:
            by_core.setdefault(core, []).append(ev)
    indexed: Dict[str, Tuple[List[dict], List[int]]] = {}
    for core, rows in by_core.items():
        rows.sort(key=lambda e: int(e.get("start") or 0))
        indexed[core] = (rows, [int(e.get("start") or 0) for e in rows])
    return indexed


def _iter_overlapping(
    rows: Sequence[dict], starts: Sequence[int], lo: int, hi: int,
) -> Iterator[dict]:
    """Yield non-overlapping slices that intersect [lo, hi)."""
    if not rows or hi <= lo:
        return
    i = bisect_right(starts, lo) - 1
    if i < 0:
        i = 0
    n = len(rows)
    while i < n:
        ev = rows[i]
        a = int(ev.get("start") or 0)
        if a >= hi:
            break
        b = int(ev.get("stop") or a)
        if b > lo:
            yield ev
        i += 1


def critical_path_rows(events: Sequence[dict], limit: int = 8) -> List[dict]:
    """Decompose the worst response windows into exec / preempt / wait / migration."""
    resp = analyze_response_times(events).get("events") or []
    if not resp:
        return []
    worst = sorted(resp, key=lambda e: -int(e.get("duration") or 0))[: max(1, min(20, limit))]
    by_core = _index_execs(events)
    migs_by_mk: Dict[str, List[dict]] = {}
    blocks_by_mk: Dict[str, List[dict]] = {}
    for m in events or []:
        if not isinstance(m, dict):
            continue
        kind = m.get("kind")
        mk = str(m.get("mk") or "")
        if kind == "migration" and mk:
            migs_by_mk.setdefault(mk, []).append(m)
        elif kind == "block" and mk:
            blocks_by_mk.setdefault(mk, []).append(m)
    out: List[dict] = []
    for ev in worst:
        lo = int(ev.get("start") or 0)
        hi = int(ev.get("stop") or lo)
        mk = str(ev.get("mk") or "")
        core = str(ev.get("core") or "")
        exec_ns = 0
        preempt_ns = 0
        exec_ev = None
        preempt_ev = None
        pools = [by_core[core]] if core and core in by_core else list(by_core.values())
        # What kept the task off the CPU ran on the core that it left, as in
        # PreemptionPairs; the task may have resumed on another one.
        gap = next((b for b in blocks_by_mk.get(mk, ())
                    if b.get("prev_core") and int(b.get("start") or 0) == lo), None)
        off_core, off_hi, off_pools = core, hi, pools
        if gap:
            off_core = str(gap.get("prev_core"))
            off_hi = min(hi, int(gap.get("stop") or hi))
            off_pools = [by_core[off_core]] if off_core in by_core else []
        for rows, starts in pools:
            for other in _iter_overlapping(rows, starts, lo, hi):
                a = int(other.get("start") or 0)
                b = int(other.get("stop") or a)
                overlap = min(b, hi) - max(a, lo)
                if overlap <= 0 or str(other.get("mk") or "") != mk:
                    continue
                exec_ns += overlap
                if exec_ev is None or overlap > int(exec_ev.get("duration") or 0):
                    exec_ev = dict(other)
                    exec_ev["duration"] = overlap
        for rows, starts in off_pools:
            for other in _iter_overlapping(rows, starts, lo, off_hi):
                a = int(other.get("start") or 0)
                b = int(other.get("stop") or a)
                overlap = min(b, off_hi) - max(a, lo)
                if overlap <= 0 or str(other.get("mk") or "") == mk:
                    continue
                preempt_ns += overlap
                if preempt_ev is None or overlap > int(preempt_ev.get("duration") or 0):
                    preempt_ev = dict(other)
                    preempt_ev["start"] = max(a, lo)
                    preempt_ev["stop"] = min(b, off_hi)
                    preempt_ev["duration"] = overlap
                    preempt_ev["jump_ns"] = max(a, lo)
                    preempt_ev["section"] = "preempt_matrix"
        wait_ns = 0
        wait_ev = None
        for blk in blocks_by_mk.get(mk, ()):
            a = int(blk.get("start") or 0)
            b = int(blk.get("stop") or a)
            overlap = min(b, hi) - max(a, lo)
            if overlap <= 0:
                continue
            wait_ns += overlap
            if wait_ev is None or overlap > int(wait_ev.get("duration") or 0):
                wait_ev = dict(blk)
                wait_ev["start"] = max(a, lo)
                wait_ev["stop"] = min(b, hi)
                wait_ev["duration"] = overlap
                wait_ev["jump_ns"] = max(a, lo)
        mig_ns = 0
        mig_ev = None
        for m in migs_by_mk.get(mk, ()):
            t = int(m.get("start") or 0)
            if lo <= t <= hi:
                dur = int(m.get("duration") or 1)
                mig_ns += dur
                if mig_ev is None or dur > int(mig_ev.get("duration") or 0):
                    mig_ev = dict(m)
        total = max(1, int(ev.get("duration") or 0))
        other_ns = max(0, total - exec_ns - preempt_ns - wait_ns - mig_ns)
        out.append({
            "task": ev.get("task"),
            "mk": mk,
            "start": lo,
            "stop": hi,
            "jump_ns": lo,
            "duration": total,
            "exec_ns": exec_ns,
            "preempt_ns": preempt_ns,
            "wait_ns": wait_ns,
            "migration_ns": mig_ns,
            "other_ns": other_ns,
            "exec_ev": exec_ev or dict(ev),
            "preempt_ev": preempt_ev,
            "wait_ev": wait_ev,
            "mig_ev": mig_ev,
            "other_ev": dict(ev),
            "section": "crit_path",
            "kind": "crit_path",
            "reason": (
                f"exec {exec_ns} · preempt {preempt_ns} · wait {wait_ns} · "
                f"mig {mig_ns} · other {other_ns}"
            ),
        })
    return out


class PreemptionPairs:
    """Victim block × overlapping exec on the core it left (or any core if unknown).

    Makes the pairs anew each time it is read and keeps none: nearly every slice
    lies in a gap of every other task, so there can be millions.
    """

    def __init__(self, events: Sequence[dict]) -> None:
        self._by_core = _index_execs(events)
        self._blocks = [
            e for e in events or [] if isinstance(e, dict) and e.get("kind") == "block"]
        self._by_victim: Dict[str, List[dict]] = {}
        for block in self._blocks:
            self._by_victim.setdefault(str(block.get("mk") or ""), []).append(block)

    def __iter__(self) -> Iterator[dict]:
        return self._scan(self._blocks)

    def for_victim(self, victim_mk: str) -> Iterator[dict]:
        return self._scan(self._by_victim.get(str(victim_mk or ""), []))

    def _scan(self, blocks: Sequence[dict]) -> Iterator[dict]:
        by_core = self._by_core
        for block in blocks:
            blo = int(block.get("start") or 0)
            bhi = int(block.get("stop") or blo)
            if bhi <= blo:
                continue
            vmk = str(block.get("mk") or "")
            core = str(block.get("prev_core") or block.get("core") or "")
            if core:
                pools = [by_core[core]] if core in by_core else []
            else:
                pools = list(by_core.values())
            for rows, starts in pools:
                for other in _iter_overlapping(rows, starts, blo, bhi):
                    if str(other.get("mk") or "") == vmk:
                        continue
                    a = int(other.get("start") or 0)
                    b = int(other.get("stop") or a)
                    overlap = min(b, bhi) - max(a, blo)
                    if overlap <= 0:
                        continue
                    yield {
                        "victim": block.get("task"),
                        "victim_mk": vmk,
                        "preemptor": other.get("task"),
                        "preemptor_mk": str(other.get("mk") or ""),
                        "core": core or other.get("core") or "",
                        "start": max(a, blo),
                        "stop": min(b, bhi),
                        "duration": overlap,
                        "jump_ns": max(a, blo),
                        "section": "preempt_matrix",
                        "kind": "preempt",
                    }


def preemption_pairs(events: Sequence[dict]) -> List[dict]:
    """All pairs as a list; use ``PreemptionPairs`` where a whole trace is added up."""
    return list(PreemptionPairs(events))


def preemption_story(
    pairs: Iterable[dict],
    victim_mk: str,
    lo: Optional[int] = None,
    hi: Optional[int] = None,
) -> str:
    """Time-ordered 'Victim → B → ISR → resumed' chain for one victim."""
    vmk = str(victim_mk or "")
    sel = []
    for p in pairs or []:
        if not isinstance(p, dict) or str(p.get("victim_mk") or "") != vmk:
            continue
        a = int(p.get("start") or 0)
        b = int(p.get("stop") or a)
        if lo is not None and hi is not None and (b <= lo or a >= hi):
            continue
        sel.append((a, -int(p.get("duration") or 0),
                    str(p.get("preemptor") or p.get("preemptor_mk") or ""), p.get("victim")))
    sel.sort(key=lambda s: s[:2])
    names: List[str] = []
    for _start, _dur, name, _victim in sel:
        if name and (not names or names[-1] != name):
            names.append(name)
        if len(names) >= 6:
            break
    victim = str((sel[0][3] if sel else "") or vmk)
    if not names:
        return f"{victim} → resumed" if victim else ""
    return f"{victim} → " + " → ".join(names) + " → resumed"


def preemptor_ranking(pairs: Iterable[dict], limit: Optional[int] = 16) -> List[dict]:
    """Victims with the largest total, at most *limit* (40); with ``None`` all, without story."""
    by_v: Dict[str, dict] = {}
    for p in pairs or []:
        vmk = str(p.get("victim_mk") or "")
        pmk = str(p.get("preemptor_mk") or "")
        if not vmk or not pmk:
            continue
        rec = by_v.setdefault(vmk, {
            "task": p.get("victim"), "mk": vmk, "count": 0, "total_ns": 0,
            "max_ns": 0, "preemptors": {}, "worst": p, "section": "preempt_matrix",
        })
        rec["count"] += 1
        dur = int(p.get("duration") or 0)
        rec["total_ns"] += dur
        if dur > rec["max_ns"]:
            rec["max_ns"] = dur
            rec["worst"] = p
        pr = rec["preemptors"].setdefault(pmk, {
            "task": p.get("preemptor"), "mk": pmk, "count": 0, "total_ns": 0,
        })
        pr["count"] += 1
        pr["total_ns"] += dur
    rows = list(by_v.values())
    rows.sort(key=lambda r: (-int(r.get("total_ns") or 0), str(r.get("task") or "")))
    if limit is not None:
        rows = rows[: max(1, min(40, limit))]
    for rec in rows:
        tops = sorted(
            rec["preemptors"].values(),
            key=lambda r: (-int(r.get("count") or 0), -int(r.get("total_ns") or 0)),
        )[:4]
        rec["top"] = tops
        rec["top_label"] = ", ".join(
            f"{t.get('task')} ({t.get('count')})" for t in tops)
        if limit is None:
            continue
        mk = str(rec.get("mk") or "")
        rec["story"] = preemption_story(
            pairs.for_victim(mk) if isinstance(pairs, PreemptionPairs) else pairs, mk)
    return rows


def preemption_matrix(pairs: Iterable[dict], limit: int = 12) -> dict:
    totals: Dict[Tuple[str, str], dict] = {}
    names: Dict[str, str] = {}
    invol: Dict[str, int] = {}
    for p in pairs or []:
        vk = str(p.get("victim_mk") or "")
        pk = str(p.get("preemptor_mk") or "")
        if not vk or not pk:
            continue
        rec = totals.setdefault((vk, pk), {"count": 0, "ns": 0, "worst": p})
        rec["count"] += 1
        rec["ns"] += int(p.get("duration") or 0)
        if int(p.get("duration") or 0) > int(rec["worst"].get("duration") or 0):
            rec["worst"] = p
        names[vk] = str(p.get("victim") or vk)
        names[pk] = str(p.get("preemptor") or pk)
        invol[vk] = invol.get(vk, 0) + int(p.get("duration") or 0)
        invol[pk] = invol.get(pk, 0) + int(p.get("duration") or 0)
    lim = max(2, min(16, int(limit or 12)))
    tasks = sorted(invol, key=lambda k: (-invol[k], names.get(k, k)))[:lim]
    task_set = set(tasks)
    cells = {}
    for (vk, pk), rec in totals.items():
        if vk not in task_set or pk not in task_set:
            continue
        worst = rec["worst"]
        cells[f"{vk}|{pk}"] = {
            "count": rec["count"],
            "ns": rec["ns"],
            "start": int(worst.get("start") or 0),
            "stop": int(worst.get("stop") or 0),
            "jump_ns": int(worst.get("jump_ns") or worst.get("start") or 0),
            "victim": names.get(vk, vk),
            "preemptor": names.get(pk, pk),
            "section": "preempt_matrix",
        }
    return {
        "tasks": [{"mk": mk, "task": names.get(mk, mk)} for mk in tasks],
        "cells": cells,
        "victims": len({vk for vk, _pk in totals}),
    }


def mutex_blocking_table(waits: Sequence[dict], limit: Optional[int] = 24) -> List[dict]:
    """Waits per task and mutex: the largest *limit* (60 at most), with ``None`` all."""
    by_key: Dict[Tuple[str, str], dict] = {}
    for w in waits or []:
        if not isinstance(w, dict):
            continue
        wk = str(w.get("waiter_mk") or "")
        obj = str(w.get("object") or "")
        if not wk or not obj:
            continue
        rec = by_key.setdefault((wk, obj), {
            "task": w.get("waiter"), "mk": wk, "object": obj,
            "owner": w.get("owner"), "count": 0, "total_ns": 0, "max_ns": 0,
            "worst": w, "section": "mutex_block",
        })
        dur = int(w.get("duration") or 0)
        rec["count"] += 1
        rec["total_ns"] += dur
        if dur > rec["max_ns"]:
            rec["max_ns"] = dur
            rec["worst"] = w
            rec["owner"] = w.get("owner")
    rows = list(by_key.values())
    rows.sort(key=lambda r: (-int(r.get("total_ns") or 0), str(r.get("task") or "")))
    return rows if limit is None else rows[: max(1, min(60, limit))]


def _mutex_wait_ns_by_task(waits: Sequence[dict]) -> Dict[str, int]:
    """Time every task waited, over all its mutexes (the table holds the largest pairs only)."""
    totals: Dict[str, int] = {}
    for w in waits or []:
        if w.get("waiter_mk") and w.get("object"):
            name = str(w.get("waiter") or w.get("waiter_mk"))
            totals[name] = totals.get(name, 0) + int(w.get("duration") or 0)
    return totals


def core_util_over_time(
    events: Sequence[dict],
    cores: Optional[Sequence[str]] = None,
    lo: Optional[int] = None,
    hi: Optional[int] = None,
    bins: int = CORE_TIME_BINS,
) -> dict:
    execs = [e for e in events or [] if isinstance(e, dict) and e.get("kind") == "exec"]
    if not execs:
        return {"cores": list(cores or []), "bins": [], "bin_ns": 0, "lo": 0, "hi": 0}
    t0 = int(lo if lo is not None else min(int(e.get("start") or 0) for e in execs))
    t1 = int(hi if hi is not None else max(int(e.get("stop") or 0) for e in execs))
    if t1 <= t0:
        t1 = t0 + 1
    n = max(4, min(32, int(bins or CORE_TIME_BINS)))
    width = max(1, (t1 - t0) / n)
    core_list = [str(c) for c in (cores or []) if c]
    busy: Dict[str, List[float]] = {}
    for ev in execs:
        core = str(ev.get("core") or "")
        if not core:
            continue
        if core not in core_list:
            core_list.append(core)
        busy.setdefault(core, [0.0] * n)
        a = int(ev.get("start") or 0)
        b = int(ev.get("stop") or a)
        if b <= t0 or a >= t1:
            continue
        a = max(a, t0)
        b = min(b, t1)
        i0 = min(n - 1, max(0, int((a - t0) / width)))
        i1 = min(n - 1, max(0, int((b - 1 - t0) / width)))
        for i in range(i0, i1 + 1):
            blo = t0 + i * width
            bhi = t0 + (i + 1) * width
            busy[core][i] += max(0.0, min(b, bhi) - max(a, blo))
    rows = []
    for i in range(n):
        start = int(t0 + i * width)
        stop = int(t0 + (i + 1) * width)
        cells = {}
        peak = 0.0
        peak_core = ""
        for c in core_list:
            ns = (busy.get(c) or [0.0] * n)[i]
            pct = 100.0 * ns / width
            cells[c] = {"ns": int(ns), "pct": round(pct, 1)}
            if pct > peak:
                peak = pct
                peak_core = c
        rows.append({
            "index": i, "start": start, "stop": stop, "jump_ns": start,
            "cells": cells, "peak_pct": round(peak, 1), "peak_core": peak_core,
            "section": "core_time",
        })
    return {
        "cores": core_list, "bins": rows, "bin_ns": int(width),
        "lo": t0, "hi": t1, "section": "core_time",
    }


def core_busy_anomalies(
    events: Sequence[dict],
    bins: int = CORE_TIME_BINS,
    lo: Optional[int] = None,
    hi: Optional[int] = None,
) -> List[dict]:
    grid = core_util_over_time(events, lo=lo, hi=hi, bins=bins)
    out: List[dict] = []
    for row in grid.get("bins") or []:
        if float(row.get("peak_pct") or 0) < 90.0:
            continue
        out.append({
            "kind": "cpu",
            "task": row.get("peak_core") or "CPU",
            "mk": row.get("peak_core") or "",
            "start": row.get("start"),
            "stop": row.get("stop"),
            "duration": int(row.get("stop") or 0) - int(row.get("start") or 0),
            "jump_ns": row.get("jump_ns"),
            "core": row.get("peak_core") or "",
            "section": "cores",
            "reason": f"CPU {row.get('peak_core')} utilization spike {row.get('peak_pct')}%",
        })
    return out


def idle_gap_anomalies(events: Sequence[dict]) -> List[dict]:
    by_core: Dict[str, List[dict]] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "exec":
            continue
        core = str(ev.get("core") or "")
        if core:
            by_core.setdefault(core, []).append(ev)
    out: List[dict] = []
    for core, group in by_core.items():
        group = sorted(group, key=lambda e: float(e.get("start") or 0))
        gaps = []
        for i in range(1, len(group)):
            gap = int(group[i].get("start") or 0) - int(group[i - 1].get("stop") or 0)
            if gap > 0:
                gaps.append((gap, int(group[i - 1].get("stop") or 0), int(group[i].get("start") or 0)))
        if len(gaps) < 4:
            continue
        vals = [g[0] for g in gaps]
        mean = sum(vals) / len(vals)
        var = sum((v - mean) ** 2 for v in vals) / len(vals)
        sigma = math.sqrt(var)
        thresh = mean + 3.0 * sigma if sigma > 0 else max(vals)
        for gap, start, stop in gaps:
            if gap > thresh and gap >= mean:
                out.append({
                    "kind": "idle",
                    "task": core,
                    "mk": core,
                    "start": start,
                    "stop": stop,
                    "duration": gap,
                    "jump_ns": start,
                    "core": core,
                    "section": "cores",
                    "reason": f"unusual idle on {core}",
                })
    return out


_SPARK_BARS = "▁▂▃▄▅▆▇█"
DISTRIBUTION_KINDS = (
    "exec", "block", "inter", "response", "dispatch", "wakeup", "preempt",
)


def sparkline(values: Sequence[int], width: int = 16) -> str:
    """Compact unicode bars for a chronological sample series."""
    vals = [int(v) for v in values or [] if int(v or 0) >= 0]
    if not vals:
        return ""
    width = max(4, min(24, int(width or 16)))
    if len(vals) > width:
        step = len(vals) / width
        buckets: List[int] = []
        for i in range(width):
            lo = int(i * step)
            hi = max(lo + 1, int((i + 1) * step))
            chunk = vals[lo:hi]
            buckets.append(int(sum(chunk) / len(chunk)) if chunk else 0)
        vals = buckets
    lo_v, hi_v = min(vals), max(vals)
    span = hi_v - lo_v
    if span <= 0:
        return _SPARK_BARS[0] * len(vals)
    return "".join(
        _SPARK_BARS[min(7, int((v - lo_v) * 7 / span))] for v in vals
    )


def distribution_metric_samples(
    events: Sequence[dict],
    kind: str,
    mk: str,
    dispatch_by_mk: Optional[dict] = None,
) -> List[int]:
    """Nanosecond samples for Distribution Explorer (one task × metric)."""
    kind = str(kind or "exec")
    mk = str(mk or "")
    if not mk:
        return []
    if kind == "dispatch":
        raw = (dispatch_by_mk or {}).get(mk) or []
        return [int(v) for v in raw if int(v or 0) > 0]
    if kind in ("response", "wakeup"):
        out: List[int] = []
        for ev in analyze_response_times(events).get("events") or []:
            if str(ev.get("mk") or ev.get("task") or "") != mk:
                continue
            dur = int(ev.get("wait_ns") if kind == "wakeup" else ev.get("duration") or 0)
            if dur > 0:
                out.append(dur)
        return out
    if kind == "preempt":
        return [
            int(p.get("duration") or 0)
            for p in PreemptionPairs(events).for_victim(mk)
            if int(p.get("duration") or 0) > 0
        ]
    return [
        int(e.get("duration") or 0)
        for e in events or []
        if isinstance(e, dict)
        and str(e.get("kind") or "") == kind
        and str(e.get("mk") or e.get("task") or "") == mk
        and int(e.get("duration") or 0) > 0
    ]


def distribution_explorer(
    events: Sequence[dict],
    kind: str,
    mk: str,
    dispatch_by_mk: Optional[dict] = None,
) -> Optional[dict]:
    """Summary + sparkline for one Distribution Explorer selection."""
    samples = distribution_metric_samples(events, kind, mk, dispatch_by_mk)
    stats = _duration_stats(samples)
    if not stats:
        return None
    plot_kind = {
        "wakeup": "block",
        "preempt": "preempt",
    }.get(str(kind or ""), str(kind or "exec"))
    row = dict(stats)
    row.update({
        "kind": str(kind or "exec"),
        "mk": mk,
        "spark": sparkline(samples),
        "plot_kind": plot_kind,
        "section": "distrib",
        "n_samples": len(samples),
    })
    return row


def unified_jitter(
    events: Sequence[dict],
    dispatch_by_mk: Optional[dict] = None,
    task_repr: Optional[dict] = None,
) -> List[dict]:
    """Jitter per task. *task_repr* names the tasks that have only dispatch samples."""
    by_mk: Dict[str, dict] = {}
    resp = analyze_response_times(events).get("events") or []

    def _ensure(mk: str, task: str) -> dict:
        return by_mk.setdefault(mk, {
            "task": task or mk, "mk": mk,
            "exec": [], "block": [], "inter": [], "response": [],
            "dispatch": [], "wakeup": [],
            "section": "jitter",
        })

    for ev in list(events or []) + resp:
        if not isinstance(ev, dict):
            continue
        mk = str(ev.get("mk") or ev.get("task") or "")
        kind = str(ev.get("kind") or "")
        if not mk or kind not in ("exec", "block", "inter", "response"):
            continue
        rec = _ensure(mk, str(ev.get("task") or mk))
        dur = int(ev.get("duration") or 0)
        if dur > 0:
            rec[kind].append(dur)
        if kind == "response":
            wait = int(ev.get("wait_ns") or 0)
            if wait > 0:
                rec["wakeup"].append(wait)
    for mk, samples in (dispatch_by_mk or {}).items():
        rec = _ensure(str(mk), _task_display_name(str(_map_get(task_repr, mk, mk))))
        rec["dispatch"].extend(int(s) for s in samples or [] if int(s or 0) > 0)
    rows: List[dict] = []
    keys = ("exec", "block", "inter", "response", "dispatch", "wakeup")
    for rec in by_mk.values():
        row = {"task": rec["task"], "mk": rec["mk"], "section": "jitter"}
        empty = True
        for key in keys:
            stats = _duration_stats(rec[key])
            row[f"{key}_jitter_ns"] = int(stats["jitter_ns"]) if stats else 0
            row[f"{key}_cv"] = float(stats["cv"]) if stats else 0.0
            if stats:
                empty = False
        if empty:
            continue
        rows.append(row)
    rows.sort(key=lambda r: (
        -max(int(r.get("response_jitter_ns") or 0), int(r.get("exec_jitter_ns") or 0),
             int(r.get("dispatch_jitter_ns") or 0)),
        str(r.get("task") or ""),
    ))
    return rows


def recurring_patterns(anomalies: Sequence[dict], min_count: int = 2) -> List[dict]:
    by_key: Dict[Tuple[str, str], dict] = {}
    for ev in anomalies or []:
        if not isinstance(ev, dict):
            continue
        task = str(ev.get("task") or ev.get("mk") or "")
        kind = str(ev.get("kind") or "")
        if not task or not kind:
            continue
        rec = by_key.setdefault((task, kind), {
            "task": task, "mk": ev.get("mk") or task, "kind": kind,
            "count": 0, "worst": ev, "section": "patterns",
        })
        rec["count"] += 1
        if int(ev.get("duration") or 0) > int(rec["worst"].get("duration") or 0):
            rec["worst"] = ev
    rows = [r for r in by_key.values() if int(r.get("count") or 0) >= min_count]
    for rec in rows:
        worst = rec["worst"]
        rec["start"] = worst.get("start")
        rec["stop"] = worst.get("stop")
        rec["jump_ns"] = worst.get("jump_ns") or worst.get("start")
        rec["duration"] = worst.get("duration")
        rec["reason"] = (
            f"{rec['count']}× {KIND_LABEL.get(rec['kind'], rec['kind'])} "
            f"for {rec['task']}"
        )
    rows.sort(key=lambda r: (-int(r.get("count") or 0), -int(r.get("duration") or 0)))
    return rows


def top_blocking_contributors(
    events: Sequence[dict],
    mutex_waits: Optional[Sequence[dict]] = None,
    limit: int = 12,
) -> List[dict]:
    """Rank tasks by mutex wait, preemption overlap, and leftover idle gap."""
    preempt: Dict[str, dict] = {}
    for p in PreemptionPairs(events):
        mk = str(p.get("victim_mk") or "")
        if not mk:
            continue
        rec = preempt.setdefault(mk, {
            "task": p.get("victim") or mk, "ns": 0, "worst": p,
        })
        dur = int(p.get("duration") or 0)
        rec["ns"] += dur
        if dur > int(rec["worst"].get("duration") or 0):
            rec["worst"] = p
    mutex: Dict[str, dict] = {}
    for w in mutex_waits or []:
        if not isinstance(w, dict):
            continue
        mk = str(w.get("waiter_mk") or w.get("mk") or "")
        if not mk:
            continue
        rec = mutex.setdefault(mk, {
            "task": w.get("waiter") or w.get("task") or mk, "ns": 0, "worst": w,
        })
        dur = int(w.get("duration") or 0)
        rec["ns"] += dur
        if dur > int(rec["worst"].get("duration") or 0):
            rec["worst"] = w
    block: Dict[str, dict] = {}
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "block":
            continue
        mk = str(ev.get("mk") or "")
        if not mk:
            continue
        rec = block.setdefault(mk, {
            "task": ev.get("task") or mk, "ns": 0, "worst": ev,
        })
        dur = int(ev.get("duration") or 0)
        rec["ns"] += dur
        if dur > int(rec["worst"].get("duration") or 0):
            rec["worst"] = ev
    keys = set(preempt) | set(mutex) | set(block)
    rows: List[dict] = []
    for mk in keys:
        mutex_ns = int((mutex.get(mk) or {}).get("ns") or 0)
        preempt_ns = int((preempt.get(mk) or {}).get("ns") or 0)
        block_ns = int((block.get(mk) or {}).get("ns") or 0)
        idle_ns = max(0, block_ns - preempt_ns)
        total = mutex_ns + preempt_ns + idle_ns
        if total <= 0:
            continue
        worst = None
        for src in (mutex.get(mk), preempt.get(mk), block.get(mk)):
            if src is None:
                continue
            cand = src.get("worst")
            if cand is None:
                continue
            if worst is None or int(cand.get("duration") or 0) > int(worst.get("duration") or 0):
                worst = cand
        task = (
            (mutex.get(mk) or {}).get("task")
            or (preempt.get(mk) or {}).get("task")
            or (block.get(mk) or {}).get("task")
            or mk
        )
        rows.append({
            "task": task,
            "mk": mk,
            "mutex_ns": mutex_ns,
            "preempt_ns": preempt_ns,
            "idle_ns": idle_ns,
            "total_ns": total,
            "worst": worst or {},
            "section": "mutex_block",
            "reason": (
                f"mutex {mutex_ns} · preempt {preempt_ns} · idle {idle_ns}"
            ),
        })
    rows.sort(key=lambda r: (-int(r.get("total_ns") or 0), str(r.get("task") or "")))
    return rows[: max(1, min(40, int(limit or 12)))]


def recurring_patterns_across(
    anomalies_a: Sequence[dict],
    anomalies_b: Sequence[dict],
    min_count: int = 1,
) -> List[dict]:
    """Anomaly kinds that repeat for the same task in both traces."""

    def _index(anoms: Sequence[dict]) -> Dict[Tuple[str, str], dict]:
        by_key: Dict[Tuple[str, str], dict] = {}
        for ev in anoms or []:
            if not isinstance(ev, dict):
                continue
            task = str(ev.get("task") or ev.get("mk") or "")
            kind = str(ev.get("kind") or "")
            if not task or not kind:
                continue
            rec = by_key.setdefault((task, kind), {"count": 0, "worst": ev})
            rec["count"] += 1
            if int(ev.get("duration") or 0) > int(rec["worst"].get("duration") or 0):
                rec["worst"] = ev
        return by_key

    need = max(1, int(min_count or 1))
    a = _index(anomalies_a)
    b = _index(anomalies_b)
    rows: List[dict] = []
    for key in set(a) & set(b):
        if a[key]["count"] < need or b[key]["count"] < need:
            continue
        task, kind = key
        wa, wb = a[key]["worst"], b[key]["worst"]
        worst = wa if int(wa.get("duration") or 0) >= int(wb.get("duration") or 0) else wb
        rows.append({
            "task": task,
            "mk": worst.get("mk") or task,
            "kind": kind,
            "count_a": a[key]["count"],
            "count_b": b[key]["count"],
            "worst": worst,
            "start": worst.get("start"),
            "stop": worst.get("stop"),
            "jump_ns": worst.get("jump_ns") or worst.get("start"),
            "duration": worst.get("duration"),
            "section": "patterns",
            "reason": (
                f"{a[key]['count']}× / {b[key]['count']}× "
                f"{KIND_LABEL.get(kind, kind)} for {task}"
            ),
        })
    rows.sort(key=lambda r: (
        -(int(r.get("count_a") or 0) + int(r.get("count_b") or 0)),
        -int(r.get("duration") or 0),
    ))
    return rows


def compare_analysis_tables(
    trace_a: Any,
    trace_b: Any,
    lo_a: Optional[int] = None,
    hi_a: Optional[int] = None,
    lo_b: Optional[int] = None,
    hi_b: Optional[int] = None,
    deadlines: Optional[dict] = None,
    row_limit: Optional[int] = 15,
) -> dict:
    """Response P99 / mutex / deadline / shared-pattern tables for Compare.

    *row_limit* caps per-task tables (default 15, matching the dialog).
    ``None`` or ``<= 0`` exports every row.
    """
    evs_a = harvest_ux_events(trace_a, lo_a, hi_a)
    evs_b = harvest_ux_events(trace_b, lo_b, hi_b)
    waits_a = mutex_waits_in_range(trace_a, lo_a, hi_a)
    waits_b = mutex_waits_in_range(trace_b, lo_b, hi_b)
    ra = analyze_response_times(evs_a).get("rows") or []
    rb = analyze_response_times(evs_b).get("rows") or []
    by_a = {str(r.get("task") or r.get("mk")): r for r in ra}
    by_b = {str(r.get("task") or r.get("mk")): r for r in rb}
    names = sorted(set(by_a) | set(by_b))
    response_rows = []
    worst_p99_a = worst_p99_b = 0
    worst_task_a = worst_task_b = ""
    scale_a = getattr(trace_a, "time_scale", None) or "ns"
    scale_b = getattr(trace_b, "time_scale", None) or "ns"
    # The times of both sides are in the finer of the two units.
    _scale, ka, kb = _common_time_scale(scale_a, scale_b)
    for name in names:
        pa = int((by_a.get(name) or {}).get("p99_ns") or 0) * ka
        pb = int((by_b.get(name) or {}).get("p99_ns") or 0) * kb
        if pa > worst_p99_a:
            worst_p99_a = pa
            worst_task_a = name
        if pb > worst_p99_b:
            worst_p99_b = pb
            worst_task_b = name
        if pa or pb:
            response_rows.append({
                "name": name, "p99_a": pa, "p99_b": pb, "delta_ns": pa - pb,
            })
    response_rows.sort(key=lambda r: -abs(int(r.get("delta_ns") or 0)))
    mutex_a = _mutex_wait_ns_by_task(waits_a)
    mutex_b = _mutex_wait_ns_by_task(waits_b)
    mutex_rows = []
    mutex_ns_a = mutex_ns_b = 0
    for name in sorted(set(mutex_a) | set(mutex_b)):
        ta = mutex_a.get(name, 0) * ka
        tb = mutex_b.get(name, 0) * kb
        mutex_ns_a += ta
        mutex_ns_b += tb
        mutex_rows.append({
            "name": name, "total_a": ta, "total_b": tb, "delta_ns": ta - tb,
        })
    mutex_rows.sort(key=lambda r: -abs(int(r.get("delta_ns") or 0)))

    def _misses(evs: Sequence[dict], scale: str) -> int:
        if not deadlines:
            return 0
        responses = analyze_response_times(evs).get("events")
        return sum(1 for _ in _deadline_misses(responses, deadlines, scale))

    misses_a, misses_b = _misses(evs_a, scale_a), _misses(evs_b, scale_b)
    # All anomalies, not the longest only: the table says how often each occurs.
    shared = recurring_patterns_across(
        detect_timeline_anomalies(
            evs_a, None, waits_a, deadlines, scale_a,
            harvest_cpu_slices(trace_a, lo_a, hi_a, evs_a), lo_a, hi_a),
        detect_timeline_anomalies(
            evs_b, None, waits_b, deadlines, scale_b,
            harvest_cpu_slices(trace_b, lo_b, hi_b, evs_b), lo_b, hi_b),
    )
    unlimited = row_limit is None
    n = 15
    if not unlimited:
        try:
            n = int(row_limit)
        except (TypeError, ValueError):
            n = 15
        if n <= 0:
            unlimited = True
    if unlimited:
        response_out, mutex_out, shared_out = (
            list(response_rows), list(mutex_rows), list(shared))
    else:
        response_out = list(response_rows)[:n]
        mutex_out = list(mutex_rows)[:n]
        shared_out = list(shared)[:6 if n == 15 else n]

    return {
        "response": response_out,
        "mutex_block": mutex_out,
        "metrics": {
            "response_p99_a": worst_p99_a,
            "response_p99_b": worst_p99_b,
            "response_p99_task_a": worst_task_a,
            "response_p99_task_b": worst_task_b,
            "mutex_ns_a": mutex_ns_a,
            "mutex_ns_b": mutex_ns_b,
            "deadline_misses_a": misses_a,
            "deadline_misses_b": misses_b,
        },
        "shared_patterns": shared_out,
    }


def compare_why(strip: Optional[dict]) -> str:
    """Deterministic one-line explanation of compare regressions."""
    regs = list((strip or {}).get("regressions") or [])
    shared = list((strip or {}).get("shared_patterns") or [])
    if not regs and not shared:
        return "No positive regressions in the compared tables."
    labels = [str(r.get("label") or "") for r in regs]
    blob = " ".join(labels).lower()
    if regs:
        parts = [f"{r.get('label')} {r.get('delta')}" for r in regs[:4]]
        why = "Largest regressions: " + "; ".join(parts) + "."
    else:
        why = "No positive regressions in the compared tables."
    if "deadline" in blob:
        why += " Open Deadlines / CPU budget and Timeline Anomalies."
    elif "response" in blob and ("mutex" in blob or "block" in blob):
        why += " Response P99 moved with blocking — check Mutex Blocking and Critical Path."
    elif "response" in blob:
        why += " Open Response Time and click p99."
    elif "mutex" in blob:
        why += " Open Mutex Blocking and Waiter × Owner."
    elif "block" in blob and ("exec" in blob or "max" in blob):
        why += " Blocking and execution tails moved together — check Waiter × Owner and Worst Events."
    elif "migrat" in blob:
        why += " Open Task × Core and Timeline Anomalies for migration bursts."
    elif "block" in blob:
        why += " Open Waiter × Owner and Blocking p95/p99."
    else:
        why += " Open the matching Statistics table and click p95/p99."
    shared = list((strip or {}).get("shared_patterns") or [])
    if shared:
        top = shared[0]
        if isinstance(top, dict):
            reason = top.get("reason") or top.get("kind") or "anomaly"
        elif isinstance(top, (list, tuple)):
            reason = top[4] if len(top) > 4 else (top[1] if len(top) > 1 else "anomaly")
        else:
            reason = str(top) or "anomaly"
        why += f" Shared pattern: {reason}."
    return why
