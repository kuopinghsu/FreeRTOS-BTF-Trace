/**
 * Universal Evidence Navigation (Step 2).
 * Lockstep with btf_viewer_pkg/evidence_nav.py.
 *
 * Show Evidence centers the Timeline, places/reuses one Evidence cursor, and
 * highlights the related Task — without silently changing Scope or Filters.
 * It never invents a jump: a finding about the whole range has none.
 */
import { findingTask, findingWorstEvent } from './incidentOverlay.js'
import { bestFindingScope, JUMP_RE } from './uxExplore.js'

export const EVIDENCE_GLYPH = '\u2197' // ↗

/** Tooltip for Evidence-affordance cells (Statistics / Findings / Compare). */
export const EVIDENCE_TOOLTIP = 'Jump to Evidence (does not change Scope or Filters)'

/** Timestamps written as `jump:N` (trace units) in Evidence strings. Every
 *  other number is a duration ("Max 30.741 ms"), a count or a share. */
export function parseEvidenceTimestamps(...texts) {
  const found = texts.flatMap(text => [...String(text || '').matchAll(JUMP_RE)])
  return [...new Set(found.map(m => Math.trunc(Number(m[1]))))]
}

export function resolveFindingEvidence(finding, events, timeMin, timeMax) {
  if (!finding || typeof finding !== 'object') {
    return {
      ok: false,
      ns: null,
      task: '',
      mk: '',
      note: '',
      multi: false,
      reason: 'No finding selected',
    }
  }

  const times = []
  for (const ev of finding.evidence || []) {
    if (!ev || typeof ev !== 'object') continue
    for (const key of ['time', 'start', 'stop', 'ns']) {
      if (ev[key] == null) continue
      const v = Number(ev[key])
      if (Number.isFinite(v)) times.push(v)
    }
  }
  times.push(
    ...parseEvidenceTimestamps(
      finding.evidence_text || '',
      finding.title || '',
      finding.text || '',
    ),
  )

  const worst = findingWorstEvent(finding, events)
  const scope = bestFindingScope(finding, events, timeMin, timeMax)
  let task = String(scope?.task || finding.task || '').trim()
  let mk = String(scope?.mk || '').trim()
  const multi = new Set(times.map(t => Math.trunc(t))).size > 1

  let ns = null
  let note = ''
  if (times.length) {
    ns = Math.trunc(Math.max(...times))
    note = multi
      ? 'Representative (latest) Evidence among multiple samples'
      : 'Evidence timestamp from finding'
  } else if (worst) {
    // The slice or gap the finding reports, as the timeline's incident marker.
    ns = Math.trunc(Number(worst.jump_ns))
    task = String(worst.task || '')
    mk = String(worst.mk || '')
    note = `Longest ${worst.kind === 'exec' ? 'slice' : 'off-CPU gap'} of ${task}`
  } else if (scope && findingTask(finding)) {
    const lo = Math.trunc(scope.lo || 0)
    const hi = Math.trunc(scope.hi || lo)
    ns = Math.trunc((lo + hi) / 2)
    note = scope.reason || 'Representative moment in finding episode'
    task = task || String(scope.task || '')
    mk = mk || String(scope.mk || '')
  }

  if (ns == null) {
    return {
      ok: false,
      ns: null,
      task,
      mk,
      note: '',
      multi: false,
      reason: 'No locatable Timeline Evidence for this finding',
    }
  }

  const tmin = Math.trunc(timeMin || 0)
  const tmax = Math.trunc(timeMax || 0)
  if (tmax > tmin) ns = Math.max(tmin, Math.min(tmax, ns))

  return {
    ok: true,
    ns,
    task,
    mk,
    note,
    multi,
    reason: '',
  }
}

export function resolveTimestampEvidence(
  ns,
  { task = '', mk = '', note = '', timeMin = 0, timeMax = 0 } = {},
) {
  if (ns == null || ns === '') {
    return {
      ok: false,
      ns: null,
      task: task || '',
      mk: mk || '',
      note: '',
      multi: false,
      reason: 'Evidence timestamp is missing or invalid',
    }
  }
  const value = Number(ns)
  if (!Number.isFinite(value)) {
    return {
      ok: false,
      ns: null,
      task: task || '',
      mk: mk || '',
      note: '',
      multi: false,
      reason: 'Evidence timestamp is missing or invalid',
    }
  }
  let out = Math.trunc(value)
  const tmin = Math.trunc(timeMin || 0)
  const tmax = Math.trunc(timeMax || 0)
  if (tmax > tmin) out = Math.max(tmin, Math.min(tmax, out))
  return {
    ok: true,
    ns: out,
    task: String(task || ''),
    mk: String(mk || ''),
    note: note || 'Evidence timestamp',
    multi: false,
    reason: '',
  }
}
