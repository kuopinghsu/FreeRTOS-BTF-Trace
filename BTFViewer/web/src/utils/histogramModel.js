/** Histogram model for metrics plots (skew-aware binning + optional CDF). */
import { percentileSampleIndex } from './statsAnalysis.js'

export const HISTOGRAM_SCALE_MODES = ['auto', 'linear', 'percentile', 'log']

const DEFAULT_BIN_COUNT = 40
const MAX_BIN_COUNT = 80
const MIN_BIN_COUNT = 12

/** Nearest rank, as in the statistics tables and the scatter plot. */
export function percentile(sorted, p) {
  const n = sorted.length
  return n === 0 ? 0 : sorted[percentileSampleIndex(n, p)]
}

export function summarizeNumericSamples(samples) {
  if (!samples || samples.length === 0) return null
  const values = [...samples].sort((a, b) => a - b)
  const n = values.length
  const avg = values.reduce((sum, value) => sum + value, 0) / n
  return {
    min: values[0],
    max: values[n - 1],
    avg,
    stddev: Math.sqrt(
      values.reduce((sum, value) => sum + ((value - avg) ** 2), 0) / n,
    ),
    p5: percentile(values, 0.05),
    p50: percentile(values, 0.5),
    p95: percentile(values, 0.95),
    p99: percentile(values, 0.99),
  }
}

/** Pick linear / percentile / log when mode is auto. */
export function detectHistogramScaleMode(values, summary) {
  if (!values.length) return 'linear'
  if (values.length < 4) return 'linear'

  const min = summary.min
  const max = summary.max
  const p5 = summary.p5
  const p95 = summary.p95
  const span = Math.max(1, max - min)
  const coreSpan = Math.max(1, p95 - p5)
  const tailRatio = max / Math.max(p95, 1)
  const crowded = coreSpan / span < 0.55

  if (min > 0) {
    const rangeRatio = max / Math.max(min, 1)
    if (rangeRatio >= 40 || (tailRatio >= 4 && crowded)) return 'log'
  }
  if (tailRatio >= 2 || crowded) return 'percentile'
  return 'linear'
}

/** A strictly-positive (hi - lo). Times that are all the same get one unit of
 * the trace; those that are not may be less than a unit apart (interrupt
 * latencies). A free-form value (e.g. a float32 tag payload) keeps its real
 * span so small-magnitude data doesn't collapse into a single bin. */
function positiveSpan(lo, hi, valueAsTime = true) {
  const span = hi - lo
  // Less than this is only the rounding of equal fractions.
  if (valueAsTime) return span >= 1 || span > Math.abs(hi) * 1e-12 ? span : 1
  if (span > 0) return span
  return Math.abs(hi) * 1e-6 || 1e-9
}

function freedmanDiaconisBinCount(values, minVal, maxVal, valueAsTime = true) {
  const n = values.length
  if (n < 2) return DEFAULT_BIN_COUNT
  const p25 = percentile(values, 0.25)
  const p75 = percentile(values, 0.75)
  const iqr = positiveSpan(p25, p75, valueAsTime)
  const binWidth = (2 * iqr) / Math.cbrt(n)
  const span = positiveSpan(minVal, maxVal, valueAsTime)
  return Math.min(MAX_BIN_COUNT, Math.max(MIN_BIN_COUNT, Math.round(span / binWidth)))
}

function shouldUseLogY(counts) {
  const positive = counts.filter(c => c > 0)
  if (positive.length < 2) return false
  const maxCount = Math.max(...positive)
  const sorted = [...positive].sort((a, b) => a - b)
  const median = sorted[Math.floor(sorted.length / 2)]
  return maxCount >= 12 && median > 0 && maxCount / median >= 8
}

function logSpacedEdges(minVal, maxVal, binCount) {
  // Callers only reach here once minVal > 0 is already established; a floor
  // of 1 would wrongly discard legitimate sub-1 positive values (e.g. a
  // float32 tag payload measured in fractions).
  const lo = minVal > 0 ? minVal : 1
  const hi = maxVal > lo ? maxVal : lo * (1 + 1e-6) + 1e-300
  const logLo = Math.log10(lo)
  const logHi = Math.log10(hi)
  const edges = []
  for (let i = 0; i <= binCount; i++) {
    edges.push(10 ** (logLo + ((logHi - logLo) * i) / binCount))
  }
  return edges
}

function binIndexForValue(value, edges) {
  const last = edges.length - 2
  if (value <= edges[0]) return 0
  if (value >= edges[last + 1]) return last
  for (let i = 0; i <= last; i++) {
    if (value < edges[i + 1]) return i
  }
  return last
}

function buildBins(values, scaleMode, summary, valueAsTime = true) {
  const min = summary.min
  const max = summary.max
  const p5 = summary.p5
  const p95 = summary.p95

  if (scaleMode === 'percentile') {
    const lo = Math.min(p5, p95)
    const hi = lo + positiveSpan(lo, Math.max(p5, p95), valueAsTime)
    const regularBins = freedmanDiaconisBinCount(values, lo, hi, valueAsTime)
    const edges = []
    const step = (hi - lo) / regularBins
    for (let i = 0; i <= regularBins; i++) edges.push(lo + step * i)
    const counts = Array.from({ length: regularBins }, () => 0)
    let overflow = 0
    let underflow = 0
    for (const value of values) {
      if (value < lo) underflow++
      else if (value > hi) overflow++
      else counts[binIndexForValue(value, edges)]++
    }
    return {
      counts,
      edges,
      displayMin: lo,
      displayMax: hi,
      overflow,
      underflow,
      hasOverflowBin: overflow > 0,
      hasUnderflowBin: underflow > 0,
      xScale: 'linear',
    }
  }

  if (scaleMode === 'log' && min > 0) {
    const binCount = DEFAULT_BIN_COUNT
    const edges = logSpacedEdges(min, max, binCount)
    const counts = Array.from({ length: binCount }, () => 0)
    for (const value of values) {
      counts[binIndexForValue(value, edges)]++
    }
    return {
      counts,
      edges,
      displayMin: min,
      displayMax: max,
      overflow: 0,
      underflow: 0,
      hasOverflowBin: false,
      hasUnderflowBin: false,
      xScale: 'log',
    }
  }

  const lo = min
  const span = positiveSpan(min, max, valueAsTime)
  const hi = lo + span
  const binCount = freedmanDiaconisBinCount(values, lo, hi, valueAsTime)
  const step = span / binCount
  const edges = []
  for (let i = 0; i <= binCount; i++) edges.push(lo + step * i)
  const counts = Array.from({ length: binCount }, () => 0)
  for (const value of values) {
    counts[binIndexForValue(value, edges)]++
  }
  return {
    counts,
    edges,
    displayMin: lo,
    displayMax: hi,
    overflow: 0,
    underflow: 0,
    hasOverflowBin: false,
    hasUnderflowBin: false,
    xScale: 'linear',
  }
}

// ── Zoom along the value axis ────────────────────────────────────────────────
// A view is the part [lo, hi] of the axis that is shown, in the unit of the
// values; null is the usual view of the scale. Desktop (stats.py `_hist_view_*`)
// and Rust (plot/hist.rs) do the same.

export const HISTOGRAM_ZOOM_CLICK = 1.5 // a click on a zoom button

/** The widest view there is, the width of the narrowest one, and whether all
 * values are whole numbers. A whole number v fills its unit [v, v + 1). */
function histogramLimits(sorted, valueAsTime) {
  const lo = sorted[0]
  const hi = sorted[sorted.length - 1]
  if (Math.max(Math.abs(lo), Math.abs(hi)) < 2 ** 53 && sorted.every(Number.isInteger)) {
    return { lo, hi: hi + 1, narrowest: 10, whole: true }
  }
  const span = positiveSpan(lo, hi, valueAsTime)
  return { lo, hi: lo + span, narrowest: span * 1e-4, whole: false }
}

/** 1, 2, 5 or 10 times a power of ten, near `raw`. */
function niceStep(raw) {
  const power = 10 ** Math.floor(Math.log10(raw))
  const part = raw / power
  return (part < 1.5 ? 1 : part < 3.5 ? 2 : part < 7.5 ? 5 : 10) * power
}

/** How many of `sorted` are below `value` (or, with `upTo`, not above it). */
function countBelow(sorted, value, upTo = false) {
  let lo = 0
  let hi = sorted.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (upTo ? sorted[mid] <= value : sorted[mid] < value) lo = mid + 1
    else hi = mid
  }
  return lo
}

function stepsBetween(first, last, step) {
  const out = []
  for (let k = first; k <= last; k++) out.push(k * step)
  return out
}

/** About `binCount` bins for a view. Their edges are at multiples of a round
 * step, so that they keep their samples while the view moves. */
function buildViewBins(sorted, view, log, binCount, whole) {
  const [lo, hi] = view
  let edges
  if (log) {
    const uLo = Math.log10(lo)
    const uHi = Math.log10(hi)
    const step = niceStep((uHi - uLo) / binCount)
    edges = stepsBetween(Math.floor(uLo / step), Math.ceil(uHi / step), step).map(u => 10 ** u)
    if (whole) {
      edges = [...new Set(edges.map(edge => Math.floor(edge + 0.5)))]
      if (edges[edges.length - 1] <= Math.floor(hi)) edges.push(Math.floor(hi) + 1)
    }
  } else {
    let step = niceStep((hi - lo) / binCount)
    if (whole) step = Math.max(1, step)
    edges = stepsBetween(Math.floor(lo / step), Math.ceil(hi / step), step)
  }
  const at = edges.map(edge => countBelow(sorted, edge))
  if (!whole) at[at.length - 1] = countBelow(sorted, edges[edges.length - 1], true)
  return {
    counts: at.slice(1).map((n, i) => n - at[i]),
    edges,
    displayMin: lo,
    displayMax: hi,
    overflow: 0,
    underflow: 0,
    hasOverflowBin: false,
    hasUnderflowBin: false,
    xScale: log ? 'log' : 'linear',
    seen: [countBelow(sorted, lo), countBelow(sorted, hi, !whole)],
  }
}

/** The round values to name on the axis of a view. */
export function viewTicks([lo, hi], log, whole) {
  if (log) {
    const first = Math.floor(Math.log10(lo))
    const last = Math.ceil(Math.log10(hi))
    for (const marks of [[1, 2, 5], [1]]) {
      const ticks = []
      for (let d = first; d <= last; d++) {
        for (const m of marks) {
          const value = m * 10 ** d
          if (value >= lo && value <= hi) ticks.push(value)
        }
      }
      if (ticks.length < 3) break
      if (ticks.length <= 7 || marks.length === 1) {
        const every = Math.ceil(ticks.length / 7)
        return ticks.filter((_, i) => i % every === 0)
      }
    }
  }
  let step = niceStep((hi - lo) / 5)
  if (whole) step = Math.max(1, step)
  return stepsBetween(Math.ceil(lo / step), Math.floor(hi / step), step)
}

/** `formatValue` with as many decimals as tell `values` from each other. */
export function viewFormat(values, formatValue) {
  for (let decimals = 3; decimals < 9; decimals++) {
    const names = values.map(value => formatValue(value, decimals))
    if (names.every((name, i) => i === 0 || name !== names[i - 1])) {
      return value => formatValue(value, decimals)
    }
  }
  return value => formatValue(value, 9)
}

/** To the axis's own, even units, and back. */
function axisMaps(log) {
  return log ? [Math.log10, u => 10 ** u] : [v => v, u => u]
}

/** The view moved, and if need be cut, to where there are values. */
function clampView(lo, hi, limits, log) {
  const [to, back] = axisMaps(log)
  let a = to(lo)
  let b = to(hi)
  const first = to(limits.lo)
  const last = to(limits.hi)
  if (a < first) {
    b += first - a
    a = first
  }
  if (b > last) {
    a -= b - last
    b = last
  }
  const near = (b - a) * 1e-9 // what is left of a zoom in and out again
  return [a <= first + near ? limits.lo : back(a), b >= last - near ? limits.hi : back(b)]
}

/** Which way there is to zoom, and whether there is a view to leave. */
export function histogramZoomStates(model) {
  if (!model) return { canIn: false, canOut: false, canFit: false }
  const { view, limits, axis } = model
  const [lo, hi] = view || [axis.lo, axis.hi]
  return {
    canIn: hi - lo > limits.narrowest * (1 + 1e-9),
    canOut: view
      ? view[0] !== limits.lo || view[1] !== limits.hi
      : model.bars.some(bar => bar.kind !== 'regular'),
    canFit: !!view,
  }
}

/** The view after a zoom by `factor` that keeps the value at `x` of the
 * picture (its middle by default) in its place. */
export function zoomHistogramView(model, factor, x = null) {
  const states = histogramZoomStates(model)
  if (factor === 1 || !(factor > 1 ? states.canIn : states.canOut)) return model?.view ?? null
  const { axis, limits, margin } = model
  const [to, back] = axisMaps(axis.log)
  const share = part => Math.min(1, Math.max(0, part))
  const plotW = model.width - margin.left - margin.right
  const at = x ?? margin.left + plotW / 2
  const value = back(to(axis.lo) + share((at - axis.x) / axis.width) * (to(axis.hi) - to(axis.lo)))
  // Beside the bars for what is below p5 and above p95 the axis has less than
  // all of the width.
  const part = share((at - margin.left) / plotW)
  let [lo, hi] = model.view || [axis.lo, axis.hi]
  const span = (to(hi) - to(lo)) / factor
  const start = to(value) - part * span
  lo = back(start)
  hi = back(start + span)
  if (hi - lo < limits.narrowest) {
    lo = Math.max(limits.lo, value - part * limits.narrowest)
    hi = lo + limits.narrowest
  }
  const view = clampView(lo, hi, limits, axis.log)
  // The usual view ends at the largest value, not at the end of its unit.
  const end = limits.hi - (limits.whole ? 1 : 0) - (hi - lo) * 1e-9
  if (factor < 1 && view[0] === limits.lo && view[1] >= end) {
    return model.scaleMode === 'percentile' ? [limits.lo, limits.hi] : null
  }
  return view
}

/** `view` moved by `part` of its width. */
export function panHistogramView(model, view, part) {
  const { axis, limits } = model
  const [to, back] = axisMaps(axis.log)
  const a = to(view[0])
  const b = to(view[1])
  const by = Math.min(to(limits.hi) - b, Math.max(to(limits.lo) - a, part * (b - a)))
  return by === 0 ? view : clampView(back(a + by), back(b + by), limits, axis.log)
}

function histSlotLayout(binSpec, plotW) {
  const { counts, hasOverflowBin, hasUnderflowBin } = binSpec
  const leading = hasUnderflowBin ? 1 : 0
  const regularSlots = counts.length
  const slotCount = leading + regularSlots + (hasOverflowBin ? 1 : 0)
  const slotW = plotW / Math.max(1, slotCount)
  return { slotCount, slotW, leading, regularSlots, regularW: regularSlots * slotW }
}

function valueToX(value, binSpec, plotW, marginLeft, valueAsTime = true) {
  const { displayMin, displayMax, xScale, hasOverflowBin, hasUnderflowBin } = binSpec
  const { slotW, leading, regularSlots, regularW } = histSlotLayout(binSpec, plotW)
  const regionLeft = marginLeft + leading * slotW

  if (hasUnderflowBin && value < displayMin) {
    return marginLeft + slotW * 0.5
  }
  if (hasOverflowBin && value > displayMax) {
    const slot = leading + regularSlots
    return marginLeft + slot * slotW + slotW * 0.5
  }

  let t
  if (xScale === 'log') {
    // xScale is only ever 'log' once displayMin > 0 is established.
    const lo = displayMin > 0 ? displayMin : 1
    const hi = displayMax > lo ? displayMax : lo * (1 + 1e-6) + 1e-300
    const logLo = Math.log10(lo)
    const logHi = Math.log10(hi)
    t = (Math.log10(Math.max(value, lo)) - logLo) / Math.max(1e-9, logHi - logLo)
  } else {
    const span = binSpec.seen
      ? displayMax - displayMin
      : positiveSpan(displayMin, displayMax, valueAsTime)
    t = (value - displayMin) / span
  }
  return regionLeft + t * regularW
}

function buildBarLayout(binSpec, plotW, plotH, margin, logY, summary) {
  const { counts, edges, hasOverflowBin, hasUnderflowBin, overflow, underflow } = binSpec
  const { slotCount, slotW } = histSlotLayout(binSpec, plotW)
  const maxCount = Math.max(1, ...counts, overflow, underflow)
  const countHeight = count => {
    if (count <= 0) return 0
    if (!logY) return (count / maxCount) * plotH
    return (Math.log10(count + 1) / Math.log10(maxCount + 1)) * plotH
  }

  const bars = []
  if (binSpec.seen) {
    const { displayMin, displayMax } = binSpec
    const xOf = edge => valueToX(
      Math.min(displayMax, Math.max(displayMin, edge)), binSpec, plotW, margin.left)
    for (let i = 0; i < counts.length; i++) {
      if (edges[i] >= displayMax || edges[i + 1] <= displayMin) continue
      // One that is cut to nothing still shows that it is there.
      const from = xOf(edges[i])
      const width = xOf(edges[i + 1]) - from
      const x = Math.min(from, margin.left + plotW - 1)
      const h = countHeight(counts[i])
      bars.push({
        index: i,
        x,
        y: margin.top + plotH - h,
        width: Math.max(1, width - 1),
        height: h,
        kind: 'regular',
        count: counts[i],
        edgeLo: edges[i],
        edgeHi: edges[i + 1],
      })
    }
    return { bars, maxCount, slotCount, slotW }
  }
  let slot = 0

  if (hasUnderflowBin) {
    const h = countHeight(underflow)
    bars.push({
      index: -1,
      x: margin.left + slot * slotW,
      y: margin.top + plotH - h,
      width: Math.max(1, slotW - 1),
      height: h,
      kind: 'underflow',
      count: underflow,
      edgeLo: summary.min,
      edgeHi: binSpec.displayMin,
      label: `<p5 (${underflow})`,
    })
    slot++
  }

  for (let i = 0; i < counts.length; i++) {
    const h = countHeight(counts[i])
    bars.push({
      index: i,
      x: margin.left + slot * slotW,
      y: margin.top + plotH - h,
      width: Math.max(1, slotW - 1),
      height: h,
      kind: 'regular',
      count: counts[i],
      edgeLo: edges[i],
      edgeHi: edges[i + 1],
    })
    slot++
  }

  if (hasOverflowBin) {
    const h = countHeight(overflow)
    bars.push({
      index: counts.length,
      x: margin.left + slot * slotW,
      y: margin.top + plotH - h,
      width: Math.max(1, slotW - 1),
      height: h,
      kind: 'overflow',
      count: overflow,
      edgeLo: binSpec.displayMax,
      edgeHi: summary.max,
      label: `>p95 (${overflow})`,
    })
  }

  return { bars, maxCount, slotCount, slotW }
}

export function histogramBarTooltip(bar, n, formatValue) {
  let line1
  if (bar.kind === 'underflow') line1 = '< p5'
  else if (bar.kind === 'overflow') line1 = '> p95'
  else line1 = `${formatValue(bar.edgeLo)}–${formatValue(bar.edgeHi)}`
  const pct = n ? Math.round((100 * bar.count) / n) : 0
  return { line1, line2: `${bar.count} of ${n} (${pct}%)` }
}

/** The names of the ends and the middle of the axis, and of the bar beside it. */
function buildXTicks(binSpec, plotW, margin, formatValue) {
  const { displayMin, displayMax, xScale, hasOverflowBin } = binSpec
  const { slotW, leading, regularSlots, regularW } = histSlotLayout(binSpec, plotW)
  const regionLeft = margin.left + leading * slotW
  const [to, back] = axisMaps(xScale === 'log')

  const ticks = [0, 0.5, 1].map((ratio, index) => ({
    index,
    x: regionLeft + ratio * regularW,
    label: formatValue(back(to(displayMin) + (to(displayMax) - to(displayMin)) * ratio)),
  }))

  if (hasOverflowBin) {
    ticks.push({
      index: ticks.length,
      x: margin.left + (leading + regularSlots + 0.5) * slotW,
      label: '>p95',
    })
  }
  return ticks
}

function buildCdfPoints(values, binSpec, plotW, plotH, margin, valueAsTime = true) {
  const n = values.length
  if (n < 2) return { points: [], ticks: [] }

  const sorted = [...values].sort((a, b) => a - b)
  const raw = []
  const add = (x, count) => {
    const pct = (count / n) * 100
    raw.push({ x, y: margin.top + plotH - (pct / 100) * plotH, pct })
  }
  const addSample = i => add(valueToX(sorted[i], binSpec, plotW, margin.left, valueAsTime), i + 1)
  if (binSpec.seen) {
    // From edge to edge; of many samples as many as there is width for.
    const [first, end] = binSpec.seen
    const every = Math.max(1, Math.ceil((end - first) / plotW))
    add(margin.left, first)
    let i = first
    for (; i < end; i += every) addSample(i)
    if (end > first && i - every !== end - 1) addSample(end - 1)
    add(margin.left + plotW, end)
  } else {
    for (let i = 0; i < n; i++) addSample(i)
  }

  // ECDF: keep the highest percentile at each x so the polyline never hooks backward.
  const points = []
  for (const pt of raw) {
    const prev = points[points.length - 1]
    if (prev && Math.abs(prev.x - pt.x) < 0.5) {
      points[points.length - 1] = pt
    } else if (!prev || pt.x >= prev.x - 0.5) {
      points.push(pt)
    }
  }

  if (points.length > 90) {
    const sampled = []
    const step = Math.ceil(points.length / 80)
    for (let i = 0; i < points.length; i += step) sampled.push(points[i])
    const last = points[points.length - 1]
    if (sampled[sampled.length - 1] !== last) sampled.push(last)
    return {
      points: sampled,
      ticks: [0, 50, 100].map((pct, index) => ({
        index,
        y: margin.top + plotH - (pct / 100) * plotH,
        label: `${pct}%`,
      })),
    }
  }

  const ticks = [0, 50, 100].map((pct, index) => ({
    index,
    y: margin.top + plotH - (pct / 100) * plotH,
    label: `${pct}%`,
  }))

  return { points, ticks }
}

function buildCaption(scaleMode, summary, binSpec, logY, formatValue, valueAsTime, formatEdge, n) {
  const parts = []
  const { seen } = binSpec
  if (seen) {
    parts.push(`zoomed to ${formatEdge(binSpec.displayMin)}–${formatEdge(binSpec.displayMax)}`)
    parts.push(`${seen[1] - seen[0]} of ${n} samples`)
  }
  if (scaleMode === 'percentile' && !seen) {
    parts.push('p5–p95 view')
    if (binSpec.overflow > 0) parts.push(`${binSpec.overflow} above p95`)
    if (binSpec.underflow > 0) parts.push(`${binSpec.underflow} below p5`)
  } else if (scaleMode === 'log') {
    parts.push(valueAsTime ? 'log-scaled duration axis' : 'log-scaled value axis')
  } else {
    parts.push('linear scale')
  }
  if (logY) parts.push('log-scaled counts')
  parts.push(`full range ${formatValue(summary.min)}–${formatValue(summary.max)}`)
  return parts.join(' · ')
}

/**
 * @param {number[]} values
 * @param {object} options
 * @param {'auto'|'linear'|'percentile'|'log'} [options.scaleMode='auto']
 * @param {(ns:number, decimals?:number)=>string} options.formatValue
 * @param {string} [options.color]
 * @param {boolean} [options.showVariability=false]
 * @param {number[]|null} [options.view=null] the part [lo, hi] of the values to show
 * @param {number} [options.width=820]
 * @param {number} [options.height=240]
 */
/** Where the names of upright lines go: names that would touch stand below each other. */
function placeNames(lines, right, top, charW) {
  const row = charW * 1.6
  const names = []
  for (const line of lines) {
    const nameW = line.label.length * charW
    // Before its line where there is no room behind it.
    const nameX = line.x + 6 + nameW > right ? line.x - 6 - nameW : line.x + 6
    let nameY = top + charW * 1.5
    while (names.some(name => Math.abs(name.nameY - nameY) < row - 0.5
      && nameX < name.nameX + name.nameW && name.nameX < nameX + nameW)) nameY += row
    names.push({ ...line, nameX, nameY, nameW })
  }
  return names
}

export function buildHistogramModel(values, options = {}) {
  const {
    scaleMode = 'auto',
    formatValue = v => String(v),
    valueAsTime = true,
    color = '#5B9BD5',
    showVariability = false,
    view = null,
    width = 820,
    height = 240,
    charW = 8,
    margin: sides = {},
  } = options

  const sorted = [...values].sort((a, b) => a - b)
  if (sorted.length === 0) return null

  const summary = summarizeNumericSamples(sorted)
  const resolvedMode = scaleMode === 'auto'
    ? detectHistogramScaleMode(sorted, summary)
    : scaleMode

  const effectiveMode = (resolvedMode === 'log' && summary.min <= 0) ? 'percentile' : resolvedMode
  const limits = histogramLimits(sorted, valueAsTime)
  const log = effectiveMode === 'log'
  let binSpec
  let formatEdge = formatValue
  if (view) {
    // As many bins as the usual view has.
    const [from, to] = effectiveMode === 'percentile'
      ? [summary.p5, summary.p95]
      : [summary.min, summary.max]
    const binCount = log
      ? DEFAULT_BIN_COUNT
      : freedmanDiaconisBinCount(sorted, from, to, valueAsTime)
    binSpec = buildViewBins(sorted, view, log, binCount, limits.whole)
    formatEdge = viewFormat(binSpec.edges, formatValue)
  } else {
    binSpec = buildBins(sorted, effectiveMode, summary, valueAsTime)
  }
  const margin = { left: 72, right: Math.max(44, 4 * charW + 12), top: 28, bottom: 38, ...sides }
  const plotW = width - margin.left - margin.right
  const plotH = height - margin.top - margin.bottom
  const logY = shouldUseLogY([...binSpec.counts, binSpec.overflow, binSpec.underflow])
  const { bars, maxCount } = buildBarLayout(binSpec, plotW, plotH, margin, logY, summary)

  const scaleX = value => valueToX(value, binSpec, plotW, margin.left, valueAsTime)
  let xTicks
  const round = view || (log && binSpec.displayMin < binSpec.displayMax)
    ? viewTicks(view || [binSpec.displayMin, binSpec.displayMax], log, limits.whole)
    : []
  if (view || round.length > 1) {
    const name = viewFormat(round, formatValue)
    xTicks = round.map((value, index) => ({ index, x: scaleX(value), label: name(value) }))
  } else {
    xTicks = buildXTicks(binSpec, plotW, margin, formatValue)
  }
  // Names stay in the picture; those that would touch the one before are left out.
  let used = -Infinity
  xTicks = xTicks.map(tick => {
    const half = tick.label.length * charW / 2
    return { ...tick, half, x: Math.max(half, Math.min(tick.x, width - half)) }
  }).filter(({ x, half }) => {
    if (x - half < used + 6) return false
    used = x + half
    return true
  })
  const inView = value => !view || (value >= view[0] && value <= view[1])
  const yTicks = Array.from({ length: 5 }, (_, index) => {
    const ratio = 1 - index / 4
    const count = logY
      ? Math.round((10 ** (Math.log10(maxCount + 1) * ratio)) - 1)
      : Math.round(maxCount * ratio)
    const barH = logY
      ? (Math.log10(count + 1) / Math.log10(maxCount + 1)) * plotH
      : (count / Math.max(1, maxCount)) * plotH
    return {
      index,
      y: margin.top + plotH - barH,
      label: String(count),
    }
  })

  const cdf = buildCdfPoints(sorted, binSpec, plotW, plotH, margin, valueAsTime)
  const refs = [
    { label: 'avg', value: summary.avg, color: '#CE93D8' },
    { label: 'p5', value: summary.p5, color: '#29B6F6' },
    { label: 'p50', value: summary.p50, color: '#4CAF50' },
    { label: 'p95', value: summary.p95, color: '#FF9800' },
  ]

  let sigmaBand = null
  if (showVariability) {
    const lo = Math.max(summary.min, summary.avg - summary.stddev)
    const hi = Math.min(summary.max, summary.avg + summary.stddev)
    const x0 = scaleX(lo)
    const x1 = scaleX(hi)
    const plotRight = width - margin.right
    const beside = view && (hi < view[0] || lo > view[1])
    if (x1 >= margin.left && x0 <= plotRight && !beside) {
      sigmaBand = {
        x: Math.max(margin.left, Math.min(x0, x1)),
        width: Math.max(1, Math.min(plotRight, Math.max(x0, x1))
          - Math.max(margin.left, Math.min(x0, x1))),
      }
    }
  }

  const { slotW, leading, regularW } = histSlotLayout(binSpec, plotW)
  return {
    width,
    height,
    margin,
    color,
    view,
    limits,
    axis: {
      x: margin.left + leading * slotW,
      width: regularW,
      lo: binSpec.displayMin,
      hi: binSpec.displayMax,
      log: binSpec.xScale === 'log',
    },
    formatEdge,
    bars,
    xTicks,
    yTicks,
    cdfPoints: cdf.points,
    cdfTicks: cdf.ticks,
    referenceLines: placeNames(refs
      .filter(ref => inView(ref.value))
      .map(ref => ({ label: ref.label, x: scaleX(ref.value), color: ref.color }))
      .filter(line => line.x >= margin.left && line.x <= width - margin.right),
    width - margin.right, margin.top, charW),
    sigmaBand,
    caption: buildCaption(
      effectiveMode, summary, binSpec, logY, formatValue, valueAsTime, formatEdge, sorted.length),
    scaleMode: effectiveMode,
    requestedScaleMode: scaleMode,
    logY,
    summary,
    sampleCount: sorted.length,
    overflowCount: binSpec.overflow,
  }
}
