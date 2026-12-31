import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import {
  buildHistogramModel,
  histogramBarTooltip,
  histogramZoomStates,
  panHistogramView,
  zoomHistogramView,
  summarizeNumericSamples,
} from '../src/utils/histogramModel.js'
import { percentileSampleIndex } from '../src/utils/statsAnalysis.js'
import { formatTime } from '../src/utils/timeFormat.js'

describe('histogram variability overlays', () => {
  it('calculates population standard deviation', () => {
    const summary = summarizeNumericSamples([10, 20, 30])
    assert.ok(summary)
    assert.ok(Math.abs(summary.stddev - Math.sqrt(200 / 3)) < 1e-9)
  })

  it('has the percentiles of the tables', () => {
    const { p5, p50, p95, p99 } = summarizeNumericSamples([10, 20, 30, 40, 50, 60, 70, 80, 90, 1000])
    assert.deepEqual([p5, p50, p95, p99], [10, 50, 1000, 1000])
    for (const n of [1, 2, 19, 20, 21, 100, 999]) {
      const summary = summarizeNumericSamples(Array.from({ length: n }, (_, i) => i))
      for (const [key, p] of [['p5', 0.05], ['p50', 0.5], ['p95', 0.95], ['p99', 0.99]]) {
        assert.equal(summary[key], percentileSampleIndex(n, p), `${key} of ${n}`)
      }
    }
  })

  it('adds the sigma band only when requested', () => {
    const options = {
      scaleMode: 'linear',
      formatValue: String,
      showVariability: true,
    }
    const model = buildHistogramModel([10, 20, 30], options)
    assert.ok(model.sigmaBand)
    assert.ok(model.sigmaBand.width > 0)
    // Min/Max are already evident from the axis extents — no marker lines.
    assert.deepEqual(
      model.referenceLines.map(line => line.label),
      ['avg', 'p5', 'p50', 'p95'],
    )

    const plain = buildHistogramModel(
      [10, 20, 30],
      { scaleMode: 'linear', formatValue: String },
    )
    assert.equal(plain.sigmaBand, null)
    assert.deepEqual(
      plain.referenceLines.map(line => line.label),
      ['avg', 'p5', 'p50', 'p95'],
    )
  })
})

describe('histogram bar hover tips', () => {
  it('puts count and bin edges on each bar', () => {
    const model = buildHistogramModel([10, 20, 30], {
      scaleMode: 'linear',
      formatValue: String,
    })
    assert.equal(model.sampleCount, 3)
    assert.ok(model.bars.length > 0)
    const populated = model.bars.find(bar => bar.count > 0)
    assert.ok(populated)
    assert.equal(typeof populated.edgeLo, 'number')
    assert.equal(typeof populated.edgeHi, 'number')
    const tip = histogramBarTooltip(populated, model.sampleCount, String)
    assert.ok(tip.line1.includes('–'))
    assert.match(tip.line2, / of 3 \(/)
  })

  it('labels overflow and underflow buckets', () => {
    assert.deepEqual(
      histogramBarTooltip({ kind: 'underflow', count: 1 }, 10, String),
      { line1: '< p5', line2: '1 of 10 (10%)' },
    )
    assert.deepEqual(
      histogramBarTooltip({ kind: 'overflow', count: 2 }, 10, String),
      { line1: '> p95', line2: '2 of 10 (20%)' },
    )
  })
})


describe('tag histogram precision', () => {
  it('preserves fractional values on linear and logarithmic axes', () => {
    for (const scaleMode of ['linear', 'log']) {
      const model = buildHistogramModel([1.14e-41, 1.13e-40], {scaleMode, valueAsTime:false, formatValue:String})
      assert.ok(model.xTicks.length)
      assert.ok(model.xTicks.every(t => Number(t.label) > 0))
    }
  })
})

// What the Python and the Rust viewer show, too: tests/test_histogram_zoom.py.
const golden = JSON.parse(readFileSync(
  new URL('../../tests/fixtures/histogram-zoom-golden.json', import.meta.url), 'utf8'))

describe('histogram size', () => {
  const values = Array.from({ length: 158 }, (_, i) => 29000 * 1.05 ** i) // to about 60 ms
  const formatValue = value => `${value}`
  const build = options => buildHistogramModel(values, { scaleMode: 'log', formatValue, ...options })

  it('fills the size it is given', () => {
    for (const [width, height] of [[383, 200], [864, 238], [1900, 700]]) {
      const { margin, bars, axis } = build({ width, height })
      assert.equal(axis.x, margin.left)
      assert.ok(Math.abs(axis.x + axis.width - (width - margin.right)) < 1e-6)
      assert.ok(Math.max(...bars.map(bar => bar.x + bar.width)) > width - margin.right - 3)
      assert.ok(Math.abs(Math.min(...bars.map(bar => bar.y)) - margin.top) < 1e-6)
    }
  })

  it('names round values up to the end of a log axis', () => {
    const names = model => model.xTicks.map(tick => tick.label)
    assert.deepEqual(names(build({})), ['100000', '1000000', '10000000'])
    const few = buildHistogramModel(values.filter(v => v < 1e6), { scaleMode: 'log', formatValue })
    assert.deepEqual(names(few), ['50000', '100000', '200000', '500000'])
    assert.equal(buildHistogramModel([7, 7, 7], { scaleMode: 'log', formatValue }).xTicks.length, 3)
  })

  it('puts names of close lines below each other', () => {
    // avg, p5 and p50 are close, p95 is at the right end.
    const close = [...Array.from({ length: 90 }, (_, i) => 1000 + i), ...Array(10).fill(9000)]
    for (const charW of [8, 12, 22 * 0.66]) {
      const { referenceLines, width, margin } = buildHistogramModel(close, { scaleMode: 'linear', formatValue, width: 383, charW })
      assert.equal(referenceLines.length, 4)
      // No row is left out: avg, p5 and p50 stand in the first three.
      const rows = referenceLines.map(a => Math.round((a.nameY - margin.top - charW * 1.5) / (charW * 1.6)))
      assert.ok(Math.max(...rows) <= 2 && new Set(rows).size === Math.max(...rows) + 1, String(rows))
      for (const [i, a] of referenceLines.entries()) {
        assert.ok(a.nameX >= margin.left - 1 && a.nameX + a.nameW <= width - margin.right, a.label)
        for (const b of referenceLines.slice(i + 1)) {
          assert.ok(Math.abs(a.nameY - b.nameY) >= charW * 1.5
            || a.nameX + a.nameW <= b.nameX || b.nameX + b.nameW <= a.nameX, `${a.label} ${b.label}`)
        }
      }
    }
  })

  it('keeps large names apart and in the picture', () => {
    for (const charW of [8, 12, 18]) {
      const { xTicks, width } = build({ width: 383, charW, margin: { left: 16, right: 16 } })
      let end = 0
      for (const { x, label } of xTicks) {
        const half = label.length * charW / 2
        assert.ok(x - half >= end && x + half <= width, `${label} at ${x}`)
        end = x + half
      }
    }
  })
})

describe('histogram zoom', () => {
  const near = (a, b, what) => assert.ok(
    Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(b)), `${what}: ${a}, not ${b}`)

  for (const { name, mode, values, after } of golden.cases) {
    it(`shows what the other viewers do: ${name}, ${mode}`, () => {
      let view = null
      golden.steps.forEach(([what, at, factor], i) => {
        const build = () => buildHistogramModel(values, { scaleMode: mode, valueAsTime: false, view })
        let model = build()
        if (what === 'zoom') {
          const { left, right } = model.margin
          view = zoomHistogramView(model, factor, left + at * (model.width - left - right))
        } else if (view) {
          view = panHistogramView(model, view, at)
        }
        const want = after[i]
        assert.equal(!!view, !!want.view, `step ${i}`)
        // The desktop viewers have their bars at whole pixels.
        const pixel = want.view && (want.view[1] - want.view[0]) / 700
        view?.forEach((edge, k) => assert.ok(Math.abs(edge - want.view[k]) <= pixel, `step ${i}: ${edge}, not ${want.view[k]}`))
        view = want.view
        model = build()
        const { canIn, canOut } = histogramZoomStates(model)
        assert.deepEqual([canIn, canOut], want.can, `step ${i}`)
        assert.deepEqual(model.bars.map(bar => bar.count), want.counts, `step ${i}`)
        near(model.bars[0].edgeLo, want.from, `step ${i}: first edge`)
        near(model.bars.at(-1).edgeHi, want.to, `step ${i}: last edge`)
      })
    })
  }

  it('zooms at the middle without a position, and out to the usual view', () => {
    const values = [20, 400, 90000]
    const build = view => buildHistogramModel(values, { scaleMode: 'linear', view })
    const view = zoomHistogramView(build(null), 1.5)
    near(view[1] - view[0], (90000 - 20) / 1.5, 'width')
    assert.equal(zoomHistogramView(build(view), 1 / 1.5), null)
  })

  it('names the ticks and the edges so that they differ', () => {
    const values = Array.from({ length: 200 }, (_, i) => 1e9 + i * 7)
    const formatValue = (v, decimals = 3) => `${(v / 1e9).toFixed(decimals)} s`
    const usual = buildHistogramModel(values, { scaleMode: 'linear', formatValue })
    const model = buildHistogramModel(values, { scaleMode: 'linear', formatValue, view: zoomHistogramView(usual, 1.1) })
    const names = model.xTicks.map(tick => tick.label)
    assert.ok(names.length > 1)
    assert.equal(new Set(names).size, names.length)
    assert.notEqual(model.formatEdge(model.bars[0].edgeLo), model.formatEdge(model.bars[0].edgeHi))
  })

  it('fills the axis with times less than a unit apart', () => {
    const ends = (values, scale, scaleMode) => {
      const model = buildHistogramModel(values, { scaleMode, formatValue: (v, decimals = 1) => formatTime(v, scale, decimals) })
      return { names: model.xTicks.map(tick => tick.label), empty: model.bars.filter(bar => !bar.count).length }
    }
    const values = Array.from({ length: 201 }, (_, i) => 0.3 + i / 400) // interrupt latencies
    for (const [scale, last] of [['us', '800.0 ns'], ['ms', '800.0 µs']]) {
      for (const mode of ['auto', 'linear', 'percentile']) {
        const { names, empty } = ends(values, scale, mode)
        assert.equal(empty, 0, `${scale} ${mode}`)
        if (mode !== 'percentile') assert.equal(names[2], last)
      }
    }
    // Equal ones still get a unit, also when they differ by rounding only.
    for (const same of [[0.3, 0.3, 0.3, 0.3, 0.3], [0.3, 0.30000000000000004]]) {
      assert.deepEqual(ends(same, 'us', 'linear').names, ['300.0 ns', '800.0 ns', '1.3 µs'])
    }
    assert.deepEqual(ends([27, 27, 27], 'ms', 'linear').names, ['27.0 ms', '27.5 ms', '28.0 ms'])
  })

  it('has nothing to zoom without samples', () => {
    assert.deepEqual(histogramZoomStates(null), { canIn: false, canOut: false, canFit: false })
    assert.equal(zoomHistogramView(null, 2), null)
  })
})
