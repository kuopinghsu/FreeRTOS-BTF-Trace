/**
 * Cursor-range BTF slice (parity with btf_viewer_pkg/btf_slice.py).
 */

import { displayNameFromMergeKey, parseTaskName, taskReprGet, tryParseBtfInt } from './colors.js'
import { SYNC_OBJECT_TARGETS } from './syncObjectAnalysis.js'

/**
 * The header and the events in [lo, hi]. With `trace`, the same trace parsed,
 * the tasks that run across `lo` or `hi` start or stop there.
 */
export function filterBtfTextToRange(text, lo, hi, trace = null) {
  let a = Number(lo)
  let b = Number(hi)
  if (!Number.isFinite(a) || !Number.isFinite(b)) {
    throw new Error('Slice range must be numeric timestamps')
  }
  a = Math.trunc(a)
  b = Math.trunc(b)
  if (b < a) [a, b] = [b, a]
  const { head, events, kept, sources } = filterBtfLines(String(text || '').split(/\r?\n/), a, b)
  const { starts, stops } = edgeLines(trace, a, b)
  const lines = [...head, ...coreLines(trace, a, sources), ...starts]
  for (const line of events) lines.push(line)
  lines.push(...stops)
  return {
    text: lines.join('\n') + (lines.length ? '\n' : ''),
    kept: kept + starts.length + stops.length,
  }
}

/** Lines that tell the core of tasks that stopped before the slice.
 *
 *  A resume can name the task that ran before instead of the core. For the
 *  first one of a core that task has no other line in the slice. */
function coreLines(trace, lo, sources) {
  const last = new Map()
  if (sources.size) {
    for (const seg of trace?.segments || []) {
      if (seg.end > lo || !sources.has(seg.task)) continue
      const old = last.get(seg.task)
      if (!old || seg.end > old.end || (seg.end === old.end && seg.start >= old.start)) {
        last.set(seg.task, seg)
      }
    }
  }
  return [...last.values()].map(
    seg => `${Math.min(seg.end, lo - 1)},${seg.core},0,T,${seg.task},0,preempt,`)
}

/** Events for the tasks that run at the edges, which the lines between `lo`
 *  and `hi` alone do not tell. */
function edgeLines(trace, lo, hi) {
  const starts = []
  const stops = []
  if (lo < hi) {
    for (const seg of trace?.segments || []) {
      if (seg.start < lo && lo < seg.end) starts.push(`${lo},${seg.core},0,T,${seg.task},0,resume,`)
      if (seg.start < hi && hi < seg.end) stops.push(`${hi},${seg.core},0,T,${seg.task},0,preempt,`)
    }
  }
  return { starts, stops }
}

export function reconstructBtfSlice(trace, lo, hi) {
  let a = Number(lo)
  let b = Number(hi)
  if (!Number.isFinite(a) || !Number.isFinite(b)) {
    throw new Error('Slice range must be numeric timestamps')
  }
  a = Math.trunc(a)
  b = Math.trunc(b)
  if (b < a) [a, b] = [b, a]
  const lines = []
  const meta = trace?.meta && typeof trace.meta === 'object' ? trace.meta : {}
  for (const [key, val] of Object.entries(meta)) {
    if (key !== 'sliced') lines.push(`#${key} ${val}`)
  }
  if (trace?.timeScale && !meta.timeScale) lines.push(`#timeScale ${trace.timeScale}`)
  lines.push(`#sliced ${a}-${b}`)
  // [time, place, rank, line]: within a tick, tasks stop before others start,
  // and everything else keeps its order, on which locks and intervals depend.
  // The switches of a core come first, or after the locks that the task that
  // ran before took or gave in this tick.
  const sti = (trace?.stiEvents || []).filter(ev => {
    const t = Math.trunc(Number(ev.time))
    return Number.isFinite(t) && t >= a && t <= b
  })
  const switchPlace = new Map()
  const switched = new Set()
  sti.forEach((ev, i) => {
    const at = `${Math.trunc(Number(ev.time))},${ev.core || 'Core_0'}`
    if (!SYNC_OBJECT_TARGETS.has(ev.target) || switched.has(at)) return
    if (ev.runner) {
      switched.add(at)
      if (!switchPlace.has(at)) switchPlace.set(at, 2 * i + 1)
    } else {
      switchPlace.set(at, 2 * i + 3)
    }
  })
  const placeOf = (time, core) => switchPlace.get(`${time},${core}`) || 0
  const events = []
  const resumed = new Set()
  const stops = []
  for (const seg of trace?.segments || []) {
    const start = Number(seg.start)
    const end = Number(seg.end)
    if (!Number.isFinite(start) || !Number.isFinite(end)) continue
    if (end < a || start > b) continue
    const s = Math.trunc(Math.max(start, a))
    const e = Math.trunc(Math.min(end, b))
    if (s >= e) continue
    const core = seg.core || 'Core_0'
    const name = String(seg.task || 'task').replace(/,/g, ' ')
    events.push([s, placeOf(s, core), 1, `${s},${core},0,T,${name},0,resume,`])
    resumed.add(`${s},${name}`)
    stops.push([e, core, name])
  }
  for (const [e, core, name] of stops) {
    // A task that goes on in the same tick, maybe on another core, only
    // resumes there: a preempt would end its new slice.
    if (!resumed.has(`${e},${name}`)) {
      events.push([e, placeOf(e, core), 0, `${e},${core},0,T,${name},0,preempt,`])
    }
  }
  sti.forEach((ev, i) => {
    const t = Math.trunc(Number(ev.time))
    const note = String(ev.note || '').replace(/\n/g, ' ')
    events.push([
      t, 2 * i + 2, 0,
      `${t},${ev.core || 'Core_0'},0,STI,${ev.target || ''},0,${ev.event || ''},${note}`,
    ])
  })
  // The tick number tells one tick that several cores report from two ticks.
  const tickCounts = trace?.tickStiCounts || []
  ;(trace?.tickStiTimes || []).forEach((tick, i) => {
    const t = Math.trunc(Number(tick))
    if (Number.isFinite(t) && t >= a && t <= b) {
      events.push([t, 2 * sti.length + 2, 0, `${t},Core_0,0,STI,TICK,0,trigger,${tickCounts[i] ?? ''}`])
    }
  })
  // The task creations up to the end of the range, as in filterBtfLines: the
  // earlier ones, which have the priorities, belong to the header.
  for (const [mk, time] of trace?.taskCreateTimes || []) {
    const t = Math.trunc(Number(time))
    if (!Number.isFinite(t) || t > b) continue
    const name = String(taskReprGet(trace, mk) || displayNameFromMergeKey(mk)).replace(/,/g, ' ')
    const pri = trace.taskBasePriority?.get(mk)
    const line = `${t},Core_0,0,T,${name},0,preempt,${pri == null ? 'task_create' : `create pri:${pri}`}`
    if (t < a) lines.push(line)
    else events.push([t, -1, 0, line])
  }
  events.sort((x, y) => x[0] - y[0] || x[1] - y[1] || x[2] - y[2])
  for (const event of events) lines.push(event[3])
  return { text: lines.join('\n') + (lines.length ? '\n' : ''), kept: events.length }
}

/** The header with the earlier task creations (their times are not part of what
 *  is drawn), the events in [lo, hi], how many these are, and the tasks that
 *  their resumes name instead of a core. */
function filterBtfLines(src, lo, hi) {
  const head = [`#sliced ${lo}-${hi}`]
  const events = []
  const sources = new Set()
  let kept = 0
  for (const raw of src) {
    const stripped = String(raw || '').trim()
    if (!stripped) continue
    if (stripped[0] === '#') {
      // Not the range of an earlier slice.
      if (!/^#\s*sliced(\s|$)/.test(stripped)) head.push(stripped)
      continue
    }
    const parts = stripped.split(',', 9)
    if (parts.length < 4) continue
    const evType = String(parts[3] || '').trim()
    if (evType === 'C') {
      head.push(stripped)
      continue
    }
    const t = tryParseBtfInt(String(parts[0] || '').trim())
    if (t == null) continue
    if (t >= lo && t <= hi) {
      events.push(stripped)
      kept += 1
      if (evType === 'T' && String(parts[6] || '').trim() === 'resume') {
        const source = parts[1].trim()
        // A name like [1/5]Task has the core.
        if (!source.startsWith('Core_') && parseTaskName(source).coreId === null) sources.add(source)
      }
    } else if (t < lo && evType === 'T' && /^\s*(task_)?create/i.test(parts[7] || '')) {
      head.push(stripped)
    }
  }
  return { head, events, kept, sources }
}
