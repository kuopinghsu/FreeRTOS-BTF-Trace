import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { collectDispatchLatencyByMk, concurrencyLevelPlotPoints } from '../src/utils/schedulerSmpMetrics.js'
import { taskMergeKey } from '../src/utils/colors.js'

const seg = (task, start, end, core = 'Core_0') => ({ task, start, end, core })
const MK = taskMergeKey('B[2]')

const resumed = (segs, times) => ({
  segByMergeKey: new Map([[MK, segs]]),
  taskCreateTimes: new Map(),
  stiEvents: times.map(time => ({ time, target: 'task', note: 'resume B[2]' })),
})

describe('dispatch latency', () => {
  it('takes the next slice, within the scope', () => {
    const trace = resumed([seg('B[2]', 50, 60), seg('B[2]', 130, 140)], [40, 60, 70, 130, 200])
    const all = collectDispatchLatencyByMk(trace).get(MK)
    assert.deepEqual(all.samples, [10, 70])
    assert.equal(all.duplicates, 2)
    assert.deepEqual(all.points.map(p => p.xNs), [50, 130])
    assert.deepEqual(collectDispatchLatencyByMk(trace, 35, 130).get(MK).samples, [10, 70])
    assert.equal(collectDispatchLatencyByMk(trace, 55, 110).has(MK), false)
  })

  it('does not read all slices for each resume', () => {
    let reads = 0
    const n = 500
    const segs = Array.from({ length: n }, (_, i) => ({
      task: 'B[2]', core: 'Core_0', get start() { reads++; return i * 10 + 5 },
    }))
    const trace = resumed(segs, segs.map((_, i) => i * 10))
    assert.deepEqual(collectDispatchLatencyByMk(trace).get(MK).samples, Array(n).fill(5))
    assert.ok(reads < 20 * n, `${reads} reads`)
  })
})

describe('concurrent active cores', () => {
  it('go on with a stretch when one task directly follows another', () => {
    const trace = {
      timeMin: 0, timeMax: 1000, coreNames: ['Core_0', 'Core_1'],
      coreSegs: new Map([
        ['Core_0', [seg('A[1]', 100, 200), seg('B[2]', 200, 300), seg('A[1]', 400, 500)]],
        ['Core_1', [seg('B[2]', 500, 600, 'Core_1')]],
      ]),
    }
    const points = level => concurrencyLevelPlotPoints(trace, level).map(p => [p.xNs, p.yValue])
    assert.deepEqual(points(1), [[100, 200], [400, 200]])
    assert.deepEqual(points(0), [[0, 100], [300, 100], [600, 400]])
  })
})
