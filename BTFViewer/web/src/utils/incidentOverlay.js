/**
 * Timeline incident markers (findings + anomalies).
 * Keep in sync with btf_viewer_pkg/ux_explore.py.
 */
import {
  detectTimelineAnomalies, eventMatchesTask, findingOverlayTimes, TASK_RE,
} from './uxExplore.js'
import { FINDING_SECTION_MAP } from './workflowAnalysis.js'

/** @param {object[]} uxEvents harvestUxEvents() rows
 *  @param {number[]} findingTimes findingOverlayTimes()
 *  @param {{ includeAnomalies?: boolean, limit?: number }} [opts]
 *  @returns {number[]} */
export function mergeIncidentOverlayTimes(uxEvents, findingTimes, opts = {}) {
  const limit = Math.max(1, Number(opts.limit) || 120)
  const out = []
  const seen = new Set()
  for (const t of findingTimes || []) {
    const n = Number(t)
    if (!Number.isFinite(n) || seen.has(n)) continue
    seen.add(n)
    out.push(n)
    if (out.length >= limit) return out
  }
  if (opts.includeAnomalies === false) return out
  for (const ev of uxEvents || []) {
    if (!ev || typeof ev !== 'object') continue
    const t = Number(ev.jump_ns ?? ev.start ?? ev.time)
    if (!Number.isFinite(t) || seen.has(t)) continue
    seen.add(t)
    out.push(t)
    if (out.length >= limit) break
  }
  return out
}

/** The task a finding is about, or else the one it names first. */
export function findingTask(finding) {
  return String(finding.task || '').trim()
    || TASK_RE.exec(`${finding.title || ''} ${finding.text || ''}`)?.[1] || ''
}

/** The longest slice or off-CPU gap of the task a finding names first.
 *  Null for findings about anything else: a share or rate over the whole scope
 *  has no single moment. */
export function findingWorstEvent(finding, events) {
  const kind = FINDING_SECTION_MAP[finding.id]
  if (kind !== 'exec' && kind !== 'block') return null
  const task = findingTask(finding)
  let worst = null
  for (const e of events || []) {
    if (e?.kind !== kind || !eventMatchesTask(e, task)) continue
    if (!worst || Number(e.duration || 0) > Number(worst.duration || 0)) worst = e
  }
  return worst
}

/** Times the timeline marks: the findings', then the Timeline Anomalies table's.
 *  `cpuSlices`, `lo` and `hi`: see detectTimelineAnomalies.
 *  @returns {number[]} */
export function incidentOverlayTimes(
  findings, events, mutexWaits = null, deadlines = null, timeScale = 'ns',
  cpuSlices = null, lo = null, hi = null,
) {
  const times = findingOverlayTimes(findings)
  for (const finding of findings || []) {
    if (!finding || typeof finding !== 'object' || findingOverlayTimes([finding]).length) continue
    const worst = findingWorstEvent(finding, events)
    if (worst) times.push(Number(worst.jump_ns))
  }
  return mergeIncidentOverlayTimes(
    detectTimelineAnomalies(events, 12, mutexWaits, deadlines, timeScale, cpuSlices, lo, hi), times)
}
