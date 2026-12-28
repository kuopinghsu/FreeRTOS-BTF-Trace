/**
 * Cursor-range BTF slice (parity with btf_viewer_pkg/btf_slice.py).
 */

import { taskLabelForMergeKey, taskReprGet, tryParseBtfInt } from './colors.js'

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
  const { head, events, kept } = filterBtfLines(String(text || '').split(/\r?\n/), a, b)
  const { starts, stops } = edgeLines(trace, a, b)
  const lines = [...head, ...starts]
  for (const line of events) lines.push(line)
  lines.push(...stops)
  return {
    text: lines.join('\n') + (lines.length ? '\n' : ''),
    kept: kept + starts.length + stops.length,
  }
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
    lines.push(`#${key} ${val}`)
  }
  if (trace?.timeScale && !meta.timeScale) lines.push(`#timeScale ${trace.timeScale}`)
  lines.push(`#sliced ${a}-${b}`)
  const events = []
  for (const seg of trace?.segments || []) {
    const start = Number(seg.start)
    const end = Number(seg.end)
    if (!Number.isFinite(start) || !Number.isFinite(end)) continue
    if (end < a || start > b) continue
    const s = Math.trunc(Math.max(start, a))
    const e = Math.trunc(Math.min(end, b))
    if (s >= e) continue
    const core = seg.core || 'Core_0'
    const mk = seg.mergeKey || seg.task || ''
    const name = String(
      taskLabelForMergeKey(trace, mk) || taskReprGet(trace, mk) || mk || 'task',
    ).replace(/,/g, ' ')
    events.push([s, `${s},${core},0,T,${name},0,resume,`])
    events.push([e, `${e},${core},0,T,${name},0,preempt,`])
  }
  for (const ev of trace?.stiEvents || []) {
    const t = Math.trunc(Number(ev.time))
    if (!Number.isFinite(t) || t < a || t > b) continue
    const note = String(ev.note || '').replace(/\n/g, ' ')
    events.push([
      t,
      `${t},${ev.core || 'Core_0'},0,STI,${ev.target || ''},0,${ev.event || ''},${note}`,
    ])
  }
  for (const tick of trace?.tickStiTimes || []) {
    const t = Math.trunc(Number(tick))
    if (Number.isFinite(t) && t >= a && t <= b) {
      events.push([t, `${t},Core_0,0,STI,TICK,0,trigger,`])
    }
  }
  events.sort((x, y) => x[0] - y[0] || String(x[1]).localeCompare(String(y[1])))
  for (const [, line] of events) lines.push(line)
  return { text: lines.join('\n') + (lines.length ? '\n' : ''), kept: events.length }
}

/** The header with the earlier task creations (their times are not part of what
 *  is drawn), the events in [lo, hi], and how many these are. */
function filterBtfLines(src, lo, hi) {
  const head = [`#sliced ${lo}-${hi}`]
  const events = []
  let kept = 0
  for (const raw of src) {
    const stripped = String(raw || '').trim()
    if (!stripped) continue
    if (stripped[0] === '#') {
      head.push(stripped)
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
    } else if (t < lo && evType === 'T' && /^\s*(task_)?create/i.test(parts[7] || '')) {
      head.push(stripped)
    }
  }
  return { head, events, kept }
}
