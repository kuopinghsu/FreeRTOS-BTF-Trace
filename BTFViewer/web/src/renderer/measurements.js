/**
 * Measurements: the time between two points, kept on the timeline as a double
 * arrow on the row it was drawn on. Same rules as the desktop app (scene.py,
 * "Ctrl+drag measurements").
 */
import { taskMergeKey } from '../utils/colors.js'
import { rowBandHeight, formatTime } from './TimelineRenderer.js'

export const MEASUREMENT_COLOR = '#FFB300'   // amber - distinct from cursor/hover/mark colours
export const MEASUREMENT_FONT = 'bold 11px monospace'
const BADGE_H = 16

/** A task in `row`: `Name[id]`. Merge keys hold NUL characters, which do not
 *  belong in a CSV file. */
function rowTaskName(mergeKey) {
  if (mergeKey[0] !== '\0') return mergeKey
  const [, id, ...name] = mergeKey.split('\0')
  return `${name.join('\0')}[${id}]`
}

/** `row` of a measurement drawn on this layout row (vertical: column). */
export function measureRowKey(row) {
  switch (row.type) {
    case 'task': return `task:${rowTaskName(row.key)}`
    case 'core': return `core:${row.key}`
    case 'core-task': return `sub:${row.coreKey}:${rowTaskName(taskMergeKey(row.taskKey))}`
    case 'sti': return `tag:${row.key}`
    default: return `interval:${row.key}`
  }
}

function rowSpan(row, vertical) {
  return vertical ? [row.x, row.x + row.colWidth] : [row.y, row.y + rowBandHeight(row)]
}

/** Key of the row nearest to *orth* (in the coordinates of *rows*), '' if none. */
export function measureRowAt(rows, orth, vertical) {
  let best = ''
  let bestDist = Infinity
  for (const row of rows || []) {
    const [lo, hi] = rowSpan(row, vertical)
    const dist = Math.max(lo - orth, orth - hi)
    if (dist < bestDist) {
      bestDist = dist
      best = measureRowKey(row)
    }
  }
  return best
}

/**
 * Centre of a measurement's row in the current view, null when not shown.
 * A task's row in one view stands for its row in the other one, and a
 * collapsed core for its tasks.
 */
export function measureRowCenter(key, rows, trace, vertical) {
  const centers = new Map()
  for (const row of rows || []) {
    const k = measureRowKey(row)
    const [lo, hi] = rowSpan(row, vertical)
    if (!centers.has(k)) centers.set(k, (lo + hi) / 2)
  }
  return centerOf(key, centers, trace)
}

function centerOf(key, centers, trace) {
  if (centers.has(key)) return centers.get(key)
  const [kind, ...rest] = String(key || '').split(':')
  if (kind !== 'task' && kind !== 'sub') return null
  const core = kind === 'sub' ? rest.shift() : ''
  const name = rest.join(':')
  const ranOn = (trace?.coreNames || []).filter(
    c => (trace.coreTaskOrder?.get(c) || []).some(raw => rowTaskName(taskMergeKey(raw)) === name))
  const tries = [`task:${name}`]
  for (const c of [...(ranOn.includes(core) ? [core] : []), ...ranOn]) {
    tries.push(`sub:${c}:${name}`, `core:${c}`)
  }
  const found = tries.find(k => centers.has(k))
  return found == null ? null : centers.get(found)
}

/**
 * Where to draw *items*. Those whose row is not shown go to the top of the
 * rows; those that would cover each other move aside.
 *
 * @param {object[]} items  measurements ({ ns, end, label, row })
 * @param {object} view
 *   vertical       time runs downwards
 *   rows, trace    layout rows (vertical: columns) of the current view
 *   rowOffset      canvas position of row coordinate 0
 *   timeStart, pxPerNs, timeOffset   canvas position of a time
 *   viewLo, viewHi visible part of the time axis (canvas px)
 *   orthLo         where the rows begin (canvas px)
 *   decimals, textWidth(text)
 * @returns {object[]} { item, text, lo, hi, a, b, orth, x, y, w, h }
 */
export function layoutMeasurements(items, view) {
  const { vertical, viewLo, viewHi, orthLo } = view
  const centers = new Map()
  for (const row of view.rows || []) {
    const k = measureRowKey(row)
    const [lo, hi] = rowSpan(row, vertical)
    if (!centers.has(k)) centers.set(k, (lo + hi) / 2 + view.rowOffset)
  }
  const byRow = new Map()
  const sorted = [...items].sort((p, q) => p.ns - q.ns || q.end - p.end || p.id - q.id)
  for (const item of sorted) {
    const lo = view.timeOffset + (item.ns - view.timeStart) * view.pxPerNs
    const hi = view.timeOffset + (item.end - view.timeStart) * view.pxPerNs
    if (hi < viewLo || lo > viewHi) continue
    const label = item.label || ''
    const text = `Δ ${formatTime(item.end - item.ns, view.trace.timeScale, view.decimals)}`
      + (label ? `  ${label.length > 24 ? `${label.slice(0, 24)}…` : label}` : '')
    const w = view.textWidth(text) + 8
    const along = vertical ? BADGE_H : w
    // The badge sits on the visible part of the line, or beside a short one.
    const mid = (Math.max(lo, viewLo) + Math.min(hi, viewHi)) / 2 - along / 2
    let badge = mid
    if (Math.min(hi, viewHi) - Math.max(lo, viewLo) < along + 24) {
      if (hi + 6 + along <= viewHi) badge = hi + 6
      else if (lo - 6 - along >= viewLo) badge = lo - 6 - along
    }
    const center = centerOf(item.row, centers, view.trace)
    if (!byRow.has(center)) byRow.set(center, [])
    byRow.get(center).push({ item, text, lo, hi, w, along, badge })
  }

  const out = []
  const lines = []
  const badges = []
  for (const [rowCenter, shapes] of [...byRow].sort((p, q) => (p[0] ?? -1e9) - (q[0] ?? -1e9))) {
    const across = vertical ? Math.max(...shapes.map(s => s.w)) : BADGE_H
    const center = rowCenter ?? orthLo + across / 2 + 4
    // Side by side in a column only the lines move: a badge is wider than the
    // column, so those that touch, in the next columns too, go below each other.
    const step = vertical ? 9 : across + 2
    for (const s of shapes) {
      const start = Math.min(s.lo, s.badge)
      const end = Math.max(s.hi, s.badge + s.along)
      let orth = center
      while (lines.some(o => Math.abs(orth - o.orth) < step && start <= o.end && o.start <= end)) orth += step
      lines.push({ start, end, orth })
      let x = vertical ? orth - s.w / 2 : s.badge
      if (vertical) {
        if (orth > orthLo) x = Math.max(x, orthLo + 2)   // not below the time column
        // A little more than the gap: rounded, the sum can be under it and
        // find the same badge for ever.
        for (let b; (b = badges.find(o => Math.abs(s.badge - o.y) < BADGE_H + 2
          && x < o.x + o.w + 2 && o.x < x + s.w + 2));) s.badge = b.y + BADGE_H + 2.5
        badges.push({ x, y: s.badge, w: s.w })
      }
      out.push({
        item: s.item,
        text: s.text,
        lo: s.lo,
        hi: s.hi,
        // Ends far out of view: a line of millions of pixels draws badly.
        a: Math.max(s.lo, viewLo - 50),
        b: Math.min(s.hi, viewHi + 50),
        orth,
        x,
        y: vertical ? s.badge : orth - BADGE_H / 2,
        w: s.w,
        h: BADGE_H,
      })
    }
  }
  return out
}

/**
 * What layoutMeasurements() placed at a point: { item, part }, null if nothing.
 * `part` is 'start', 'end', or 'body' for the line and the badge.
 */
export function measurementAt(shapes, x, y, vertical) {
  const [t, o] = vertical ? [y, x] : [x, y]
  for (const s of [...shapes].reverse()) {   // the topmost first
    if (Math.abs(o - s.orth) <= 5) {
      // The middle of a short line still moves all of it.
      const inner = Math.min(8, (s.hi - s.lo) / 3)
      if (t - s.lo >= -5 && t - s.lo <= inner) return { item: s.item, part: 'start' }
      if (t - s.hi >= -inner && t - s.hi <= 5) return { item: s.item, part: 'end' }
      if (t >= s.lo && t <= s.hi) return { item: s.item, part: 'body' }
    }
    if (x >= s.x && x <= s.x + s.w && y >= s.y && y <= s.y + s.h) return { item: s.item, part: 'body' }
  }
  return null
}

/**
 * { ns, end } of *m* once *part* of it is dragged *by* that much, inside *lo*
 * to *hi*. 'body' keeps the time between them; an end can pass the other one.
 */
export function movedMeasurement(m, part, by, lo, hi, snap = t => t) {
  if (part === 'body') {
    const to = Math.round(snap(m.ns + by)) - m.ns
    const shift = Math.max(lo - m.ns, Math.min(to, hi - m.end))
    return { ns: m.ns + shift, end: m.end + shift }
  }
  const [at, other] = part === 'start' ? [m.ns, m.end] : [m.end, m.ns]
  let to = Math.max(lo, Math.min(Math.round(snap(at + by)), hi))
  if (to === other) to += at > other ? 1 : -1
  return { ns: Math.min(to, other), end: Math.max(to, other) }
}

/** The row of a measurement on row *key* that is dragged from one place to
 *  another: as many rows on as the pointer went. */
export function movedMeasureRow(key, rows, trace, vertical, from, to) {
  const nearest = orth => {
    let best = 0
    let bestDist = Infinity
    rows.forEach((row, i) => {
      const [lo, hi] = rowSpan(row, vertical)
      const dist = Math.max(lo - orth, orth - hi)
      if (dist < bestDist) [best, bestDist] = [i, dist]
    })
    return best
  }
  if (!rows?.length) return key
  const start = nearest(from)
  let i = nearest(to)
  if (i === start) return key
  const center = measureRowCenter(key, rows, trace, vertical)
  if (center !== null) i += nearest(center) - start
  return measureRowKey(rows[Math.max(0, Math.min(i, rows.length - 1))])
}

/** The arrow heads of a shape, as triangles of canvas points. */
export function measureArrows(shape, vertical) {
  const pt = (t, o) => (vertical ? [o, t] : [t, o])
  const heads = []
  for (const [tip, sign, shown] of [
    [shape.lo, 1, shape.a === shape.lo], [shape.hi, -1, shape.b === shape.hi]]) {
    if (!shown) continue
    heads.push([
      pt(tip, shape.orth),
      pt(tip + sign * 6, shape.orth - 3),
      pt(tip + sign * 6, shape.orth + 3),
    ])
  }
  return heads
}

/** Draw the shapes of layoutMeasurements(), inside the rows area only. */
export function drawMeasurements(ctx, shapes, { vertical, clip, selectedId = null }) {
  if (!shapes.length) return
  ctx.save()
  ctx.beginPath()
  ctx.rect(...clip)
  ctx.clip()
  ctx.font = MEASUREMENT_FONT
  ctx.textAlign = 'left'
  ctx.textBaseline = 'middle'
  for (const s of shapes) {
    const line = () => {
      ctx.beginPath()
      ctx.moveTo(...(vertical ? [s.orth, s.a] : [s.a, s.orth]))
      ctx.lineTo(...(vertical ? [s.orth, s.b] : [s.b, s.orth]))
      ctx.stroke()
    }
    if (selectedId !== null && s.item.id === selectedId) {
      ctx.strokeStyle = 'rgba(255,255,255,0.35)'
      ctx.lineWidth = 6
      line()
    }
    ctx.strokeStyle = MEASUREMENT_COLOR
    ctx.fillStyle = MEASUREMENT_COLOR
    ctx.lineWidth = 1.6
    line()
    for (const [p, q, r] of measureArrows(s, vertical)) {
      ctx.beginPath()
      ctx.moveTo(...p)
      ctx.lineTo(...q)
      ctx.lineTo(...r)
      ctx.closePath()
      ctx.fill()
    }
  }
  for (const s of shapes) {   // above every line
    if (selectedId !== null && s.item.id === selectedId) {
      ctx.fillStyle = 'rgba(255,255,255,0.6)'
      ctx.fillRect(s.x - 2, s.y - 2, s.w + 4, s.h + 4)
    }
    ctx.fillStyle = MEASUREMENT_COLOR
    ctx.fillRect(s.x, s.y, s.w, s.h)
    ctx.fillStyle = '#000000'
    ctx.fillText(s.text, s.x + 4, s.y + s.h / 2 + 1)
  }
  ctx.restore()
}
