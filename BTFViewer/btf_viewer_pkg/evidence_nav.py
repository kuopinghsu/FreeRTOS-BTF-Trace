"""Universal Evidence Navigation (Step 2).

One shared contract for jumping from analytical results (Findings, Statistics,
AI, Migration, Compare) to concrete Timeline Evidence.

Rules (lockstep with ``web/src/utils/evidenceNav.js``):

* Center the Timeline on the Evidence timestamp.
* Place or reuse a single Evidence cursor at that time (does **not** redefine
  Scope / C1–Cn analysis window).
* Highlight the related Task when known.
* Never silently change Scope or Filters.
* A finding without a timestamp of its own goes to the slice or off-CPU gap it
  reports (the one the timeline's incident marker shows), or else to the
  longest episode of the task it names (as ``best_finding_scope``).
* When no exact Evidence can be located, return ``ok=False`` with a reason —
  callers show a status message instead of inventing a jump.
"""
from __future__ import annotations

from typing import Any, Dict, List, Optional, Sequence

from .ux_explore import _JUMP_ANY_CASE_RE, best_finding_scope, finding_task, finding_worst_event

# Visible affordance glyph used next to actionable Evidence timestamps.
EVIDENCE_GLYPH = "\u2197"  # ↗

# Tooltip for Evidence-affordance cells (Statistics / Findings / Compare).
EVIDENCE_TOOLTIP = "Jump to Evidence (does not change Scope or Filters)"


def parse_evidence_timestamps(*texts: str) -> List[int]:
    """Timestamps written as ``jump:N`` (trace units) in Evidence strings.

    Every other number is a duration ("Max 30.741 ms"), a count or a share.
    """
    return list(dict.fromkeys(
        int(float(t)) for text in texts for t in _JUMP_ANY_CASE_RE.findall(str(text or ""))))


def resolve_finding_evidence(
    finding: Optional[dict],
    events: Sequence[dict],
    time_min: float,
    time_max: float,
) -> Dict[str, Any]:
    """Resolve Timeline Evidence for an Analysis Finding without changing Scope.

    Returns a dict:
      ok, ns, task, mk, note, multi, reason
    """
    if not isinstance(finding, dict):
        return {
            "ok": False,
            "ns": None,
            "task": "",
            "mk": "",
            "note": "",
            "multi": False,
            "reason": "No finding selected",
        }

    times: List[float] = []
    for ev in finding.get("evidence") or []:
        if not isinstance(ev, dict):
            continue
        for key in ("time", "start", "stop", "ns"):
            try:
                if ev.get(key) is not None:
                    times.append(float(ev[key]))
            except (TypeError, ValueError):
                continue
    times.extend(
        float(t)
        for t in parse_evidence_timestamps(
            str(finding.get("evidence_text") or ""),
            str(finding.get("title") or ""),
            str(finding.get("text") or ""),
        )
    )

    worst = finding_worst_event(finding, events)
    scope = best_finding_scope(finding, events, time_min, time_max)
    task = str((scope or {}).get("task") or finding.get("task") or "").strip()
    mk = str((scope or {}).get("mk") or "").strip()
    multi = len(set(int(t) for t in times)) > 1

    ns: Optional[int] = None
    note = ""
    if times:
        # Prefer the latest evidence sample when several exist (tail / worst).
        ns = int(max(times))
        note = "Evidence timestamp from finding"
        if multi:
            note = "Representative (latest) Evidence among multiple samples"
    elif worst is not None:
        ns = int(worst["jump_ns"])
        task = str(worst.get("task") or "")
        mk = str(worst.get("mk") or "")
        what = "slice" if worst["kind"] == "exec" else "off-CPU gap"
        note = f"Longest {what} of {task}"
    elif scope is not None and finding_task(finding):
        # Fall back to mid-point of recommended episode — still no Scope change.
        lo = int(scope.get("lo") or 0)
        hi = int(scope.get("hi") or lo)
        ns = (lo + hi) // 2
        note = str(scope.get("reason") or "Representative moment in finding episode")
        task = task or str(scope.get("task") or "")
        mk = mk or str(scope.get("mk") or "")

    if ns is None:
        return {
            "ok": False,
            "ns": None,
            "task": task,
            "mk": mk,
            "note": "",
            "multi": False,
            "reason": "No locatable Timeline Evidence for this finding",
        }

    tmin = int(time_min)
    tmax = int(time_max)
    if tmax > tmin:
        ns = max(tmin, min(tmax, ns))

    return {
        "ok": True,
        "ns": int(ns),
        "task": task,
        "mk": mk,
        "note": note,
        "multi": multi,
        "reason": "",
    }


def resolve_timestamp_evidence(
    ns: Any,
    *,
    task: str = "",
    mk: str = "",
    note: str = "",
    time_min: float = 0,
    time_max: float = 0,
) -> Dict[str, Any]:
    """Wrap a concrete timestamp (Statistics cell / AI jump / Compare delta)."""
    try:
        value = int(ns)
    except (TypeError, ValueError):
        return {
            "ok": False,
            "ns": None,
            "task": task or "",
            "mk": mk or "",
            "note": "",
            "multi": False,
            "reason": "Evidence timestamp is missing or invalid",
        }
    tmin = int(time_min or 0)
    tmax = int(time_max or 0)
    if tmax > tmin:
        value = max(tmin, min(tmax, value))
    return {
        "ok": True,
        "ns": value,
        "task": str(task or ""),
        "mk": str(mk or ""),
        "note": note or "Evidence timestamp",
        "multi": False,
        "reason": "",
    }
