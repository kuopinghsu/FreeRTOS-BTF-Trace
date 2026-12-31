/**
 * RTOS scheduling analysis helpers (parity with desktop btf_viewer.py).
 */

import { segFullyInRange } from './statsRange.js'
import { bisectLeft, bisectRight } from './bisect.js'
import { parseTaskName, taskMergeKey, taskDisplayName, isIdleTaskName, taskReprGet } from './colors.js'
import { formatTime } from './timeFormat.js'
import { roundHalfEven } from './numericFormat.js'

/** @returns {{ prev: object|null, next: object|null, index: number, total: number }} */
export function segCoreNeighbors(trace, seg) {
  const segs = trace.coreSegs?.get(seg.core) || []
  const n = segs.length
  if (!n) return { prev: null, next: null, index: 0, total: 0 }
  let idx = -1
  for (let i = 0; i < n; i++) {
    const s = segs[i]
    if (s.start === seg.start && s.end === seg.end && s.task === seg.task) {
      idx = i
      break
    }
  }
  if (idx < 0) return { prev: null, next: null, index: 0, total: n }
  return {
    prev: idx > 0 ? segs[idx - 1] : null,
    next: idx + 1 < n ? segs[idx + 1] : null,
    index: idx + 1,
    total: n,
  }
}

/** Off-CPU gaps between consecutive slices of the same task. */
export function blockingTimeSamples(segs, lo, hi) {
  if (!segs || segs.length < 2) return []
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  const samples = []
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    if (lo != null && hi != null) {
      if (!segFullyInRange(prev, lo, hi) || !segFullyInRange(nxt, lo, hi)) continue
    }
    const gap = nxt.start - prev.end
    if (gap > 0) samples.push(gap)
  }
  return samples
}

/**
 * True when `s` is a slice still running at trace end, cut at `timeMax`.
 * Its length is only a lower bound, so slice-duration samples and the
 * max/min/percentile finders skip it (CPU% still counts it).
 */
export function segOpenAtEnd(s, trace) {
  const open = trace?.openAtEndTasks
  if (!open || !open.size) return false
  return s.end === trace.timeMax && open.has(s.task)
}

/** On-CPU slice durations for one task's segment list, IDLE/TICK not filtered here. */
export function execSliceSamples(segs, lo, hi, trace = null) {
  if (!segs) return []
  const out = []
  for (const s of segs) {
    const d = s.end - s.start
    if (d <= 0) continue
    if (lo != null && hi != null && !segFullyInRange(s, lo, hi)) continue
    if (segOpenAtEnd(s, trace)) continue
    out.push(d)
  }
  return out
}

function _gcd(a, b) {
  a = Math.abs(a); b = Math.abs(b)
  while (b) { [a, b] = [b, a % b] }
  return a
}

/** Effective timestamp grid in the trace's native unit — parity with `_nominal_resolution` (B11). */
export function nominalResolution(trace) {
  const byMk = trace?.segByMergeKey
  if (!byMk) return 1
  let g = 0
  let n = 0
  for (const [, segs] of byMk) {
    for (const s of segs) {
      if (s.start) g = _gcd(g, s.start)
      if (s.end) g = _gcd(g, s.end)
      n += 1
      if (n >= 4000 || g === 1) break
    }
    if (n >= 4000 || g === 1) break
  }
  return Math.max(1, g)
}

/** Percent of `samples` at or below `res` (0 when empty). */
export function resolutionLimitedPct(samples, res) {
  if (!samples?.length || res <= 0) return 0
  let low = 0
  for (const s of samples) if (s <= res) low += 1
  return (100 * low) / samples.length
}

/** Flat sample list feeding a timing table (`kind` = 'exec' | 'block'), IDLE/TICK excluded. */
export function allTimingSamples(trace, kind, lo, hi) {
  const out = []
  const byMk = trace?.segByMergeKey
  if (!byMk) return out
  for (const [mk, segs] of byMk) {
    const { name } = parseTaskName(taskReprGet(trace, mk) || mk)
    if (isIdleTaskName(name) || name === 'TICK') continue
    const s = kind === 'block'
      ? blockingTimeSamples([...segs], lo, hi)
      : execSliceSamples([...segs], lo, hi, trace)
    for (const v of s) out.push(v)
  }
  return out
}

/** One-line quantisation caveat for a timing table, or '' — parity with `_resolution_note`. */
export function resolutionNote(trace, samples) {
  if (!samples?.length) return ''
  const res = nominalResolution(trace)
  if (res <= 1) return ''
  const pct = resolutionLimitedPct(samples, res)
  if (pct < 15) return ''
  return `${pct.toFixed(0)}% of samples are at or below the ~${formatTime(res, trace.timeScale)} `
    + 'timestamp grid; tail percentiles near that value may be quantisation artefacts.'
}

/** Plot points for blocking-time distribution (x = resume time, y = gap ns). */
export function blockingTimePlotPoints(segs, lo, hi) {
  if (!segs || segs.length < 2) return []
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  const points = []
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    if (lo != null && hi != null) {
      if (!segFullyInRange(prev, lo, hi) || !segFullyInRange(nxt, lo, hi)) continue
    }
    const gap = nxt.start - prev.end
    if (gap > 0) {
      points.push({ xNs: nxt.start, yValue: gap, payload: nxt, prev })
    }
  }
  return points
}

/** Max/min without spread — safe for very large arrays (e.g. 500k-line traces). */
export function maxNs(values) {
  if (!values?.length) return 0
  let m = values[0]
  for (let i = 1; i < values.length; i++) {
    if (values[i] > m) m = values[i]
  }
  return m
}

export function minNs(values) {
  if (!values?.length) return 0
  let m = values[0]
  for (let i = 1; i < values.length; i++) {
    if (values[i] < m) m = values[i]
  }
  return m
}

/** Core segments overlapping [lo, hi] via start-time bisect. */
export function coreSegsInRange(trace, core, lo, hi) {
  const segs = trace?.coreSegs?.get?.(core) || []
  if (!segs.length || lo == null || hi == null) return segs
  const starts = trace.coreSegStarts?.get?.(core)
  if (!starts?.length) return segs
  const i0 = Math.max(0, bisectLeft(starts, lo) - 1)
  const i1 = bisectRight(starts, hi)
  return typeof segs.slice === 'function' ? segs.slice(i0, i1) : (() => {
    const out = []
    for (let i = i0; i < i1; i++) out.push(segs[i])
    return out
  })()
}

/** Context-switch count and inter-slice core gaps within optional scope. */
export function schedulingStats(trace, lo, hi) {
  if (lo == null && hi == null
      && trace?.schedCtxSwitches != null
      && Array.isArray(trace.schedCoreGaps)) {
    return {
      contextSwitches: trace.schedCtxSwitches,
      coreGaps: trace.schedCoreGaps,
      gapMax: trace.schedGapMax ?? maxNs(trace.schedCoreGaps),
    }
  }
  let contextSwitches = 0
  const gaps = []
  let gapMax = 0
  const cores = trace.coreNames || []
  for (const core of cores) {
    const segs = coreSegsInRange(trace, core, lo, hi)
    for (let i = 1; i < segs.length; i++) {
      const prev = segs[i - 1]
      const curr = segs[i]
      if (lo != null && hi != null && !(curr.start >= lo && curr.start <= hi)) continue
      contextSwitches += 1
      const gap = curr.start - prev.end
      const g = gap > 0 ? gap : 0
      gaps.push(g)
      if (g > gapMax) gapMax = g
    }
  }
  return { contextSwitches, coreGaps: gaps, gapMax }
}

/** Longest-duration slice in segs (respecting cursor scope). */
export function findWcetSegment(segs, lo, hi, trace = null) {
  let best = null
  let bestD = 0
  for (const s of segs || []) {
    const d = s.end - s.start
    if (d <= 0) continue
    if (lo != null && hi != null && !segFullyInRange(s, lo, hi)) continue
    if (segOpenAtEnd(s, trace)) continue
    if (d > bestD) {
      bestD = d
      best = s
    }
  }
  return best
}

/** Shortest-duration slice in segs (respecting cursor scope). */
export function findBcetSegment(segs, lo, hi, trace = null) {
  let best = null
  let bestD = null
  for (const s of segs || []) {
    const d = s.end - s.start
    if (d <= 0) continue
    if (lo != null && hi != null && !segFullyInRange(s, lo, hi)) continue
    if (segOpenAtEnd(s, trace)) continue
    if (bestD == null || d < bestD) {
      bestD = d
      best = s
    }
  }
  return best
}

/** Resume slice for min/max off-CPU gap between activations. */
export function findExtremeBlockingSegment(segs, lo, hi, findMax = true) {
  if (!segs || segs.length < 2) return null
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  let bestSeg = null
  let bestGap = null
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    if (lo != null && hi != null) {
      if (!segFullyInRange(prev, lo, hi) || !segFullyInRange(nxt, lo, hi)) continue
    }
    const gap = nxt.start - prev.end
    if (gap <= 0) continue
    if (bestGap == null || (findMax ? gap > bestGap : gap < bestGap)) {
      bestGap = gap
      bestSeg = nxt
    }
  }
  return bestSeg
}

/** Activation slice for min/max inter-arrival gap. */
export function findExtremeInterArrivalSegment(segs, lo, hi, findMax = true) {
  if (!segs || segs.length < 2) return null
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  let bestSeg = null
  let bestGap = null
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    const gap = nxt.start - prev.start
    if (gap <= 0) continue
    if (lo != null && hi != null && (nxt.start < lo || nxt.start > hi)) continue
    if (bestGap == null || (findMax ? gap > bestGap : gap < bestGap)) {
      bestGap = gap
      bestSeg = nxt
    }
  }
  return bestSeg
}

/** Index of the p-quantile in a sorted n-sample list (stats-table formula). */
export function percentileSampleIndex(n, p) {
  if (n <= 0) return 0
  return Math.min(n - 1, Math.max(0, Math.ceil(n * Number(p)) - 1))
}

/** Slice at percentile p of duration. */
export function findPercentileExecSegment(segs, p, lo, hi, trace = null) {
  const samples = []
  for (const s of segs || []) {
    const d = s.end - s.start
    if (d <= 0) continue
    if (lo != null && hi != null && !segFullyInRange(s, lo, hi)) continue
    if (segOpenAtEnd(s, trace)) continue
    samples.push([d, s])
  }
  if (!samples.length) return null
  samples.sort((a, b) => a[0] - b[0])
  return samples[percentileSampleIndex(samples.length, p)][1]
}

/** Resume slice at percentile p of off-CPU gap. */
export function findPercentileBlockingSegment(segs, p, lo, hi) {
  if (!segs || segs.length < 2) return null
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  const samples = []
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    if (lo != null && hi != null) {
      if (!segFullyInRange(prev, lo, hi) || !segFullyInRange(nxt, lo, hi)) continue
    }
    const gap = nxt.start - prev.end
    if (gap > 0) samples.push([gap, nxt])
  }
  if (!samples.length) return null
  samples.sort((a, b) => a[0] - b[0])
  return samples[percentileSampleIndex(samples.length, p)][1]
}

/** Activation slice at percentile p of inter-arrival gap. */
export function findPercentileInterArrivalSegment(segs, p, lo, hi) {
  if (!segs || segs.length < 2) return null
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  const samples = []
  for (let i = 1; i < ordered.length; i++) {
    const prev = ordered[i - 1]
    const nxt = ordered[i]
    const gap = nxt.start - prev.start
    if (gap <= 0) continue
    if (lo != null && hi != null && (nxt.start < lo || nxt.start > hi)) continue
    samples.push([gap, nxt])
  }
  if (!samples.length) return null
  samples.sort((a, b) => a[0] - b[0])
  return samples[percentileSampleIndex(samples.length, p)][1]
}

function _gapBeforeSegment(segs, seg, kind) {
  if (!segs?.length || !seg) return null
  const ordered = [...segs].sort((a, b) => a.start - b.start)
  const idx = ordered.findIndex(s => s === seg
    || (s.start === seg.start && s.end === seg.end && s.task === seg.task))
  if (idx <= 0) return null
  const prev = ordered[idx - 1]
  const nxt = ordered[idx]
  if (kind === 'inter') return nxt.start - prev.start
  return nxt.start - prev.end
}

/** Annotation note for Min/Max table navigation to an extreme segment. */
export function extremeSegmentNote(trace, mk, kind, seg, findMax) {
  if (!seg || !trace) return ''
  const repr = taskReprGet(trace, mk) || mk
  const name = taskDisplayName(repr)
  const fmt = v => formatTime(v, trace.timeScale)
  const tag = findMax ? 'max' : 'min'
  if (kind === 'exec') {
    const d = seg.end - seg.start
    return `${name} ${tag} observed slice: ${fmt(d)} at ${fmt(seg.start)}`
  }
  const segs = trace.segByMergeKey?.get(mk) || []
  const gap = _gapBeforeSegment(segs, seg, kind)
  const gapStr = gap != null ? fmt(gap) : '?'
  if (kind === 'block') {
    return `${name} ${tag} off-CPU gap: ${gapStr} before ${fmt(seg.start)}`
  }
  if (kind === 'inter') {
    return `${name} ${tag} inter-arrival: ${gapStr} at ${fmt(seg.start)}`
  }
  return `${name} at ${fmt(seg.start)}`
}

/** Annotation note of a p50/p95/p99 cell: the value of the cell, not of the slice it jumps to. */
export function percentileSegmentNote(trace, mk, kind, seg, p) {
  if (!seg || !trace) return ''
  const name = taskDisplayName(taskReprGet(trace, mk) || mk)
  const fmt = v => formatTime(v, trace.timeScale)
  const value = kind === 'exec'
    ? seg.end - seg.start
    : _gapBeforeSegment(trace.segByMergeKey?.get(mk) || [], seg, kind)
  const label = { exec: 'execution', block: 'blocking', inter: 'inter-arrival' }[kind] || kind
  return `${name} p${Math.round(p * 100)} ${label}: ${value != null ? fmt(value) : '?'} at ${fmt(seg.start)}`
}

/** Build multi-line tooltip text for a segment hover. */
export function segmentTooltipLines(trace, seg, formatTimeFn, taskDisplayNameFn, decimals = 3) {
  if (!seg) return []
  const scale = trace?.timeScale || 'ns'
  const dur = seg.end - seg.start
  const lines = [
    { key: 'Task', val: seg.task, bold: true },
    { key: 'Core', val: seg.core },
    { key: 'Start', val: formatTimeFn(seg.start, scale, decimals) },
    { key: 'End', val: formatTimeFn(seg.end, scale, decimals) },
    { key: 'Duration', val: formatTimeFn(dur, scale, decimals) },
  ]
  if (trace) {
    const { prev, next, index, total } = segCoreNeighbors(trace, seg)
    if (index > 0) lines.push({ key: 'Slice', val: `#${index}/${total} on ${seg.core}` })
    if (prev) {
      lines.push({
        key: '← Prev',
        val: `${taskDisplayNameFn(prev.task)} (${formatTimeFn(prev.end, scale, decimals)})`,
      })
    }
    if (next) {
      lines.push({
        key: '→ Next',
        val: `${taskDisplayNameFn(next.task)} (${formatTimeFn(next.start, scale, decimals)})`,
      })
    }
    if (prev) {
      const gap = seg.start - prev.end
      if (gap > 0) lines.push({ key: 'Gap before', val: formatTimeFn(gap, scale, decimals) })
    }
  }
  return lines
}

/** @typedef {{ mk: string, preemptor: string, timeNs: number, durationNs: number, payload: object }} PreemptionEvent */

/** Max victim/preemptor pairs shown in the statistics table (full data may be larger). */
export const PREEMPTION_CHAIN_MAX_ROWS = 2000

/** All of `iterPreemptionEvents` as an array.
 *  @returns {PreemptionEvent[]} */
export function collectPreemptionEvents(trace, lo, hi) {
  return [...iterPreemptionEvents(trace, lo, hi)]
}

/**
 * Preemption events one at a time: nearly every slice lies in a gap of every
 * other task, so a long trace with many tasks has millions of them.
 * @returns {Generator<PreemptionEvent>}
 */
export function* iterPreemptionEvents(trace, lo, hi) {
  const coreSegs = trace?.coreSegs
  if (!coreSegs || !trace?.segByMergeKey) return

  const coreStarts = new Map()
  for (const [core, segs] of coreSegs) {
    coreStarts.set(core, segs.map(s => s.start))
  }

  for (const [mk, segs] of trace.segByMergeKey) {
    if (!segs || segs.length < 2) continue
    const repr = taskReprGet(trace, mk) || mk
    const { name } = parseTaskName(repr)
    if (isIdleTaskName(name) || name === 'TICK') continue

    const ordered = [...segs].sort((a, b) => a.start - b.start)
    for (let i = 1; i < ordered.length; i++) {
      const prev = ordered[i - 1]
      const nxt = ordered[i]
      const gapStart = prev.end
      const gapEnd = nxt.start
      if (gapEnd <= gapStart) continue
      if (lo != null && hi != null) {
        if (!segFullyInRange(prev, lo, hi) || !segFullyInRange(nxt, lo, hi)) continue
      }

      // Preemptors ran on the same core the victim was on when descheduled (prev slice).
      const core = prev.core
      const coreSegList = coreSegs.get(core)
      if (!coreSegList) continue
      const starts = coreStarts.get(core)
      const iStart = Math.max(0, bisectRight(starts, gapStart) - 1)
      for (let j = iStart; j < coreSegList.length; j++) {
        const cs = coreSegList[j]
        if (cs.start >= gapEnd) break
        if (cs.end <= gapStart) continue
        const preemptorMk = taskMergeKey(cs.task)
        if (preemptorMk === mk) continue
        const preRepr = taskReprGet(trace, preemptorMk) || cs.task
        const { name: preName } = parseTaskName(preRepr)
        if (isIdleTaskName(preName)) continue
        const ovLo = Math.max(cs.start, gapStart)
        const ovHi = Math.min(cs.end, gapEnd)
        const overlap = ovHi - ovLo
        if (overlap <= 0) continue
        yield {
          mk,
          preemptor: taskDisplayName(preRepr),
          timeNs: ovLo,
          durationNs: overlap,
          payload: cs,
        }
      }
    }
  }
}

/**
 * Preemption Chain Analysis.
 * For each blocking gap of a victim task, finds which tasks ran on the same
 * core during that gap (the preemptors).
 *
 * @param {object} trace
 * @param {number|null} lo
 * @param {number|null} hi
 * @returns {{ rows: Array, truncated: boolean }}
 */
export function preemptionChainRows(trace, lo, hi) {
  const scale = trace?.timeScale || 'ns'
  const data = new Map()

  for (const ev of iterPreemptionEvents(trace, lo, hi)) {
    if (!data.has(ev.mk)) data.set(ev.mk, new Map())
    const victimMap = data.get(ev.mk)
    if (!victimMap.has(ev.preemptor)) victimMap.set(ev.preemptor, { count: 0, total: 0, max: 0 })
    const rec = victimMap.get(ev.preemptor)
    rec.count += 1
    rec.total += ev.durationNs
    rec.max = Math.max(rec.max, ev.durationNs)
  }

  const rows = []
  for (const [mk, preemptors] of data) {
    const repr = taskReprGet(trace, mk) || mk
    const victimDisp = taskDisplayName(repr)
    for (const [preDisp, { count, total, max }] of preemptors) {
      const avg = roundHalfEven(total / count)
      rows.push({
        mk,
        victim: victimDisp,
        preemptor: preDisp,
        count,
        totalNs: total,
        avgNs: avg,
        maxNs: max,
        total: formatTime(total, scale),
        avg: formatTime(avg, scale),
        max: formatTime(max, scale),
      })
    }
  }

  rows.sort((a, b) => b.totalNs - a.totalNs || a.victim.localeCompare(b.victim) || a.preemptor.localeCompare(b.preemptor))
  const truncated = rows.length > PREEMPTION_CHAIN_MAX_ROWS
  const out = truncated ? rows.slice(0, PREEMPTION_CHAIN_MAX_ROWS) : rows
  return { rows: out, truncated }
}

/** Plot points for one victim/preemptor pair. */
export function preemptionChainPlotPoints(trace, victimMk, preemptorDisp, lo, hi) {
  const points = []
  for (const ev of iterPreemptionEvents(trace, lo, hi)) {
    if (ev.mk !== victimMk || ev.preemptor !== preemptorDisp) continue
    points.push({ xNs: ev.timeNs, yValue: ev.durationNs, payload: ev.payload })
  }
  return points
}

// ---------------------------------------------------------------------------
// Off-CPU gap classification (review items A1 Switch Reason, A4 Ready-Gap).
// Parity with parser.py `_classify_offcpu_gaps`.
// ---------------------------------------------------------------------------

const OFFCPU_STI_WINDOW = 50
export const OFFCPU_GAP_KINDS = ['preempted', 'blocked', 'suspended', 'period_wait', 'unknown']

function hasTimeNear(sortedTimes, t, window) {
  const i = bisectLeft(sortedTimes, t - window)
  return i < sortedTimes.length && sortedTimes[i] <= t + window
}

function hasSyncCause(sortedTimes, cores, t, core, window) {
  let i = bisectLeft(sortedTimes, t - window)
  while (i < sortedTimes.length && sortedTimes[i] <= t + window) {
    if (cores[i] === core) return true
    i += 1
  }
  return false
}

/**
 * Per task (merge key) → array of `[gapNs, kind]` for every off-CPU gap between
 * consecutive slices. `kind` ∈ OFFCPU_GAP_KINDS.
 * @returns {Map<string, Array<[number, string]>>}
 */
export function classifyOffCpuGaps(trace, lo, hi) {
  const out = new Map()
  const coreSegs = trace?.coreSegs
  if (!coreSegs || !trace?.segByMergeKey) return out
  const coreStarts = new Map()
  for (const [core, segs] of coreSegs) coreStarts.set(core, segs.map(s => s.start))

  const syncTimes = []
  const syncCores = []
  const byTgt = trace.stiEventsByTarget
  for (const tgt of ['mutex', 'sem', 'queue']) {
    for (const ev of (byTgt?.get?.(tgt) || [])) {
      const note = ev.note || ''
      if (note.startsWith('take') || note.startsWith('recv')) {
        syncTimes.push(ev.time)
        syncCores.push(ev.core)
      }
    }
  }
  // sort the two parallel arrays by time
  const order = syncTimes.map((_, i) => i).sort((a, b) => syncTimes[a] - syncTimes[b])
  const st = order.map(i => syncTimes[i])
  const sc = order.map(i => syncCores[i])

  const suspendByMk = new Map()
  for (const ev of (byTgt?.get?.('task') || [])) {
    const note = ev.note || ''
    if (!note.startsWith('suspend')) continue
    const m = /^suspend\s+(.+)$/.exec(note)
    if (!m) continue
    const smk = taskMergeKey(m[1].trim())
    if (!suspendByMk.has(smk)) suspendByMk.set(smk, [])
    suspendByMk.get(smk).push(ev.time)
  }
  for (const lst of suspendByMk.values()) lst.sort((a, b) => a - b)

  for (const [mk, segs] of trace.segByMergeKey) {
    if (!segs || segs.length < 2) continue
    const { name: tname } = parseTaskName(taskReprGet(trace, mk) || mk)
    if (isIdleTaskName(tname) || tname === 'TICK') continue
    const ordered = [...segs].sort((a, b) => a.start - b.start)
    const gaps = []
    const susp = suspendByMk.get(mk) || []
    for (let i = 1; i < ordered.length; i++) {
      const prev = ordered[i - 1]
      const nxt = ordered[i]
      const g0 = prev.end
      const g1 = nxt.start
      if (g1 <= g0) continue
      if (lo != null && hi != null && !(segFullyInRange(prev, lo, hi) && segFullyInRange(nxt, lo, hi))) continue
      const gap = g1 - g0
      const core = prev.core
      const cslist = coreSegs.get(core) || []
      const cstarts = coreStarts.get(core) || []
      let nonIdle = 0
      let idle = 0
      let j = Math.max(0, bisectRight(cstarts, g0) - 1)
      for (; j < cslist.length; j++) {
        const cs = cslist[j]
        if (cs.start >= g1) break
        if (cs.end <= g0) continue
        const ov = Math.min(cs.end, g1) - Math.max(cs.start, g0)
        if (ov <= 0) continue
        const cmk = taskMergeKey(cs.task)
        if (cmk === mk) continue
        const cn = parseTaskName(taskReprGet(trace, cmk) || cs.task).name
        if (isIdleTaskName(cn)) idle += ov
        else if (cn !== 'TICK') nonIdle += ov
      }
      let kind
      if (nonIdle > 0) kind = 'preempted'
      else if (susp.length && hasTimeNear(susp, g0, OFFCPU_STI_WINDOW)) kind = 'suspended'
      else if (hasSyncCause(st, sc, g0, core, OFFCPU_STI_WINDOW)) kind = 'blocked'
      else if (idle >= 0.8 * gap) kind = 'period_wait'
      else kind = 'unknown'
      gaps.push([gap, kind, g1])
    }
    if (gaps.length) out.set(mk, gaps)
  }
  return out
}
