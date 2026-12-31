import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { histogramZoomStates, panHistogramView, summarizeNumericSamples, zoomHistogramView } from '../src/utils/histogramModel.js'
import { buildPlotTimeAxis, spreadNames } from '../src/utils/plotTimeAxis.js'
import { percentileSampleIndex } from '../src/utils/statsAnalysis.js'
import { formatTime } from '../src/utils/timeFormat.js'

const margin = { left: 100, right: 20, top: 10, bottom: 30 }
const build = (xs, view = null) => buildPlotTimeAxis(xs, {
  view, width: 520, margin, formatTime: (value, decimals) => formatTime(value, 'ns', decimals),
})

// The same numbers are in BTFViewer/tests/test_histogram_zoom.py and in hist.rs.
test('the samples over time zoom', () => {
  const xs = Array.from({ length: 101 }, (_, i) => 1e9 + i * 1e6)
  const all = build(xs)
  assert.equal(all.caption, 'Samples over time')
  assert.equal(all.xTicks.length, 3)
  assert.deepEqual(histogramZoomStates(all), { canIn: true, canOut: false, canFit: false })
  const view = zoomHistogramView(all, 5, 100 + 0.25 * 400)
  assert.deepEqual(view, [1.02e9, 1.04e9])
  const part = build(xs, view)
  assert.equal(part.caption, 'zoomed to 1.0200 s–1.0400 s · 21 of 101 samples')
  assert.deepEqual(part.xTicks.map(t => t.label), ['1.020 s', '1.025 s', '1.030 s', '1.035 s', '1.040 s'])
  assert.deepEqual(xs.filter(part.inView).length, 21)
  assert.equal(part.scaleX(1.02e9), 100)
  assert.equal(part.scaleX(1.04e9), 500)
  assert.deepEqual(panHistogramView(part, view, 0.5), [1.03e9, 1.05e9])
  assert.equal(zoomHistogramView(part, 0.2, 100 + 0.25 * 400), null)
})

test('one sample has nothing to zoom', () => {
  const one = build([5])
  assert.deepEqual(histogramZoomStates(one), { canIn: false, canOut: false, canFit: false })
  assert.equal(one.scaleX(5), 100)
})

test('the lines of the scatter plot are named with their exact value', () => {
  const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
  const source = /^const scatterModel = (computed\(\(\) => \{[\s\S]*?^\}\))$/m.exec(panel)[1]
  const names = (yMax) => {
    const scope = {
      computed: fn => fn(),
      plotData: { value: { kind: 'exec', color: '#000', points: [{ xNs: 0, yValue: yMax }, { xNs: 9, yValue: 1 }] } },
      scatterSize: { value: { width: 800, height: 300, charW: 8 } },
      scatterZoom: { view: { value: null } },
      props: { trace: { timeScale: 'us' }, tagRepresentations: {} },
      PLOT_VARIABILITY_KINDS: new Set(),
      maxNs: values => Math.max(...values),
      _summarizeNumericSamples: () => null,
      buildPlotTimeAxis,
      spreadNames,
      formatTime,
    }
    return new Function(...Object.keys(scope), `return ${source}`)(...Object.values(scope)).yTicks.map(t => t.label)
  }
  assert.deepEqual(names(99), ['99.000 µs', '74.250 µs', '49.500 µs', '24.750 µs', '0.000 ns'])
  assert.deepEqual(names(10), ['10.000 µs', '7.500 µs', '5.000 µs', '2.500 µs', '0.000 ns'])
})

test('percentile lines of the samples are those of the histogram and the tables', () => {
  const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
  const code = /^function _summarizeNumericSamples\([\s\S]*?^}$/m.exec(panel)[0]
  const summarize = new Function('percentileSampleIndex', `${code}\nreturn _summarizeNumericSamples`)(percentileSampleIndex)
  const samples = [1000, ...Array.from({ length: 19 }, (_, i) => i + 1)]
  const { p5, p50, p95 } = summarize(samples)
  assert.deepEqual([p5, p50, p95], [1, 10, 19])
  const histogram = summarizeNumericSamples(samples)
  assert.deepEqual([p5, p50, p95], [histogram.p5, histogram.p50, histogram.p95])
})

// The same numbers are in BTFViewer/tests/test_histogram_zoom.py.
test('names beside the samples keep apart', () => {
  assert.deepEqual(spreadNames([20, 100, 60], 12, 200), [20, 100, 60])
  assert.deepEqual(spreadNames([195, 200, 200, 90], 12, 200), [176, 188, 200, 90])
  assert.deepEqual(spreadNames([50, 50, 55, 50], 12, 200), [50, 62, 86, 74])
  assert.deepEqual(spreadNames([], 12, 200), [])
})
