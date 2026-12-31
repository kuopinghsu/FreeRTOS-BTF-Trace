/** The samples of the Tick Interval Distribution chart: those of Trace Health (TICK). */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { finalizeAndEnrich } from '../src/parser/tracePack.js'
import { distributionTraceContext } from '../src/utils/aiTools.js'
import { decompressBtfBytes } from '../src/utils/btfLoad.js'
import { tickHealthReport } from '../src/utils/tickHealth.js'
import { formatTime } from '../src/utils/timeFormat.js'

const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
const code = /^function _buildTickDistPlot\([\s\S]*?^}$/m.exec(panel)[0]
const buildTickDistPlot = new Function('scopeSuffix', 'formatTime', `${code}\nreturn _buildTickDistPlot`)(() => '', formatTime)

describe('Tick Interval Distribution', () => {
  it('leaves out caught-up ticks', async () => {
    const file = new URL('../../../tracedata/example-4cores.btf.gz', import.meta.url)
    const trace = finalizeAndEnrich(await parseBtf(
      decompressBtfBytes(new Uint8Array(readFileSync(file)), 'example-4cores.btf.gz')))
    const n = trace.tickStiTimes.length
    const scopes = [null, { lo: trace.tickStiTimes[n >> 2], hi: trace.tickStiTimes[(3 * n) >> 2] }]
    for (const range of scopes) {
      const { tickDeltas, tickCount } = tickHealthReport(trace, range?.lo, range?.hi)
      const { points } = buildTickDistPlot(trace, range)
      assert.deepEqual(points.map(p => p.yValue), tickDeltas)
      assert.deepEqual(points.map(p => p.index), points.map((_, i) => i))
      if (!range) assert.ok(points.length < tickCount - 1)
      assert.deepEqual(
        distributionTraceContext(trace, '', 'tick', range?.lo, range?.hi).values,
        tickDeltas.filter(d => d > 0).slice(0, 8000))
    }
  })

  it('has no samples when all ticks are the same one, and all of them without counts', () => {
    const trace = { tickStiTimes: [0, 30, 60], tickStiCounts: [5, 5, 5], timeScale: 'us' }
    assert.deepEqual(buildTickDistPlot(trace, null).points, [])
    assert.deepEqual(buildTickDistPlot({ ...trace, tickStiCounts: [null, null, null] }, null).points.map(p => p.yValue), [30, 30])
    assert.deepEqual(buildTickDistPlot({ tickStiTimes: [0, 30], timeScale: 'us' }, null).points.map(p => p.yValue), [30])
  })
})
