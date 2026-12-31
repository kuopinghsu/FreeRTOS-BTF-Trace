/** Averages that end in .5 go to the even number, as Python's round() does. */
import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { avgInt } from '../src/utils/latencyMetrics.js'
import { intervalStatsRows } from '../src/utils/intervalAnalysis.js'
import { computeCursorRangeStats } from '../src/utils/rangeStats.js'
import { switchOverheadRows } from '../src/utils/schedulerSmpMetrics.js'
import { formatMigrationRate } from '../src/utils/migrationAnalysis.js'
import { formatGeneral, toFixedEven } from '../src/utils/numericFormat.js'

describe('formats of Python', () => {
  it('put halves on the even digit', () => {
    for (const [value, digits, text] of [
      [6.25, 1, '6.2'], [18.75, 1, '18.8'], [-6.25, 1, '-6.2'], [12.5, 0, '12'], [13.5, 0, '14'],
      [0.125, 2, '0.12'], [3.0625, 3, '3.062'], [0.15, 1, '0.1'], [0.25, 1, '0.2'], [7, 1, '7.0'],
    ]) assert.equal(toFixedEven(value, digits), text)
    assert.equal(formatMigrationRate(49, 0, 16, 'us').label, '3.062/tick')
  })

  it('choose the notation after the rounding', () => {
    for (const [value, text] of [
      [123456.5, '123456'], [12345.25, '12345.2'], [999999.5, '1e+06'], [99999.96, '100000'],
      [-2.5, '-2.5'], [0.00001234, '1.234e-05'], [0.000125, '0.000125'],
    ]) assert.equal(formatGeneral(value), text)
  })
})

describe('averages ending in .5', () => {
  it('in the notes', () => {
    assert.deepEqual([[2, 3], [3, 4], [2, 2]].map(avgInt), [2, 4, 2])
  })

  it('in Interval Analysis', () => {
    const inst = (startNs, durationNs) => ({ id: 0, startNs, stopNs: startNs + durationNs, durationNs })
    const trace = {
      timeScale: 'ns', timeMin: 0, timeMax: 1000, intervalIds: [0],
      intervalInstances: [inst(0, 10), inst(100, 15)],
      intervalInstancesById: new Map([[0, [inst(0, 10), inst(100, 15)]]]),
      segByMergeKey: new Map(),
    }
    const [row] = intervalStatsRows(trace, 0, 1000)
    // Avg 12.5, sigma 2.5.
    assert.deepEqual([row.avgNs, row.sigmaNs], [12, 2])
  })

  it('in the range of the cursors and in Switch Overhead', () => {
    const seg = (start, end) => ({ start, end, core: 'Core_0', task: 'A' })
    const segs = [seg(0, 10), seg(12, 27), seg(30, 40), seg(45, 60)]
    const trace = {
      timeScale: 'ns', timeMin: 0, timeMax: 60, coreNames: ['Core_0'], segments: segs,
      coreSegs: new Map([['Core_0', segs.slice(0, 3)]]),
      segByMergeKey: new Map([['A', segs]]), taskRepr: new Map([['A', 'A']]),
    }
    assert.equal(computeCursorRangeStats(trace, [0, 60], 0).dAvg, '12 ns')
    // Gaps of 2 and 3 ns.
    assert.equal(switchOverheadRows(trace)[0].avgNs, 2)
  })
})
