import { viewFormat, viewTicks } from './histogramModel.js'

/** `ys` moved apart, so that each name has `gap` for itself and none is below `bottom`. */
export function spreadNames(ys, gap, bottom) {
  const moved = [...ys]
  const order = ys.map((_, i) => i).sort((a, b) => ys[a] - ys[b])
  for (let k = 1; k < order.length; k++) {
    moved[order[k]] = Math.max(moved[order[k]], moved[order[k - 1]] + gap)
  }
  let room = bottom
  for (const i of order.reverse()) {
    moved[i] = Math.min(moved[i], room)
    room = moved[i] - gap
  }
  return moved
}

/**
 * The time axis of a chart with samples at the times `xs`.
 *
 * It has what `zoomHistogramView` and its like need of a model.
 *
 * @param {number[]} xs
 * @param {object} options
 * @param {[number, number]|null} [options.view] the part to show, or all
 * @param {number} [options.charW] the width of a character of the names
 * @param {(t: number, decimals?: number) => string} options.formatTime
 */
export function buildPlotTimeAxis(xs, { view = null, width, margin, charW = 8, formatTime }) {
  let first = Infinity
  let last = -Infinity
  for (const x of xs) {
    if (x < first) first = x
    if (x > last) last = x
  }
  const limits = { lo: first, hi: Math.max(last, first + 1), narrowest: 10, whole: false }
  const [lo, hi] = view || [limits.lo, limits.hi]
  const plotW = width - margin.left - margin.right
  const scaleX = value => margin.left + ((value - lo) / (hi - lo)) * plotW
  const inView = value => lo <= value && value <= hi

  let caption = 'Samples over time'
  let ticks = [0, 0.5, 1].map(ratio => Math.round(lo + (hi - lo) * ratio))
  let format = formatTime
  if (view) {
    ticks = viewTicks(view, false, true)
    format = viewFormat(ticks, formatTime)
    const edge = viewFormat([lo, lo + (hi - lo) / 100], formatTime)
    const seen = xs.reduce((n, x) => n + inView(x), 0)
    caption = `zoomed to ${edge(lo)}–${edge(hi)} · ${seen} of ${xs.length} samples`
  }
  // Names that would touch the one before are left out.
  let used = -Infinity
  const xTicks = ticks.map((value, index) => ({ index, x: scaleX(value), label: format(value) }))
    .filter(({ x, label }) => {
      const half = label.length * charW / 2
      if (view && x - half < used + 6) return false
      used = x + half
      return true
    })
  return {
    width,
    margin,
    view,
    limits,
    axis: { x: margin.left, width: plotW, lo, hi, log: false },
    bars: [],
    scaleMode: 'linear',
    scaleX,
    inView,
    xTicks,
    caption,
  }
}
