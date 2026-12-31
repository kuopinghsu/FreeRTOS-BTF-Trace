/** Jumps from a percentile cell or a plot point: the note has the value that was
 *  clicked, and the timeline gets a real slice to highlight. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { plotPointSegment } from '../src/utils/plotPointEndpoints.js'
import { dispatchLatencyPlotPoints } from '../src/utils/schedulerSmpMetrics.js'
import {
  findPercentileBlockingSegment, findPercentileExecSegment, findPercentileInterArrivalSegment,
  percentileSampleIndex, percentileSegmentNote,
} from '../src/utils/statsAnalysis.js'
import { taskDisplayName, taskMergeKey, taskReprGet } from '../src/utils/colors.js'
import { formatTime } from '../src/utils/timeFormat.js'
import { analyzeResponseTimes, harvestUxEvents } from '../src/utils/uxExplore.js'

const RAW = '[0/0001]Run'
const mk = taskMergeKey(RAW)
const seg = (start, end) => ({ task: RAW, core: 'Core_0', start, end })
const segs = [seg(0, 100), seg(1000, 1010), seg(5000, 5030)]
const trace = {
  timeScale: 'ns', timeMin: 0, timeMax: 9000,
  segByMergeKey: new Map([[mk, segs]]),
  taskRepr: new Map([[mk, RAW]]),
  taskCreateTimes: new Map(),
  stiEvents: [
    { target: 'task', note: `resume ${RAW}`, time: 940 },
    { target: 'task', note: `resume ${RAW}`, time: 4700 },
  ],
}

function jump(kind, p) {
  const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
  const code = /^function jumpToPercentile\([\s\S]*?^}$/m.exec(panel)[0]
  const sent = []
  const scope = {
    props: { trace }, statsRange: { value: null }, emit: (name, data) => sent.push(data),
    findPercentileBlockingSegment, findPercentileExecSegment, findPercentileInterArrivalSegment,
    percentileSampleIndex, percentileSegmentNote, dispatchLatencyPlotPoints,
    taskDisplayName, taskReprGet, formatTime,
  }
  new Function(...Object.keys(scope), `${code}\nreturn jumpToPercentile`)(...Object.values(scope))(mk, kind, p)
  assert.equal(sent.length, 1, kind)
  return sent[0]
}

describe('percentile cells', () => {
  const ns = v => formatTime(v, 'ns')

  it('note the value of the cell, not the run time of the slice after a gap', () => {
    const name = taskDisplayName(RAW)
    assert.equal(jump('exec', 0.95).note, `${name} p95 execution: ${ns(100)} at ${ns(0)}`)
    assert.equal(jump('block', 0.95).note, `${name} p95 blocking: ${ns(3990)} at ${ns(5000)}`)
    assert.equal(jump('block', 0.5).note, `${name} p50 blocking: ${ns(900)} at ${ns(1000)}`)
    assert.equal(jump('inter', 0.95).note, `${name} p95 inter-arrival: ${ns(4000)} at ${ns(5000)}`)
  })

  it('jump for the dispatch latency too', () => {
    const { ns: at, note, segment } = jump('dispatch', 0.95)
    assert.equal(at, 5000)
    assert.equal(segment, segs[2])
    assert.equal(note, `${taskDisplayName(RAW)} — p95 dispatch latency (${ns(300)} ready→run)`)
  })
})

describe('slice highlighted for a plot point', () => {
  it('is the one that completes a response', () => {
    const { events } = analyzeResponseTimes(harvestUxEvents(trace))
    assert.equal(events.length, 3)
    events.forEach((ev, i) => assert.equal(plotPointSegment(trace, 'response', ev), segs[i]))
  })

  it('is the one in which the waiter goes on after a mutex wait', () => {
    const wait = { waiter: 'Run[1]', waiter_mk: mk, owner_mk: 'x', object: 'm', start: 50, stop: 1010 }
    assert.equal(plotPointSegment(trace, 'mutex_wait', wait), segs[2])
    assert.equal(plotPointSegment(trace, 'mutex_wait', { ...wait, stop: 1005 }), segs[1])
    assert.equal(plotPointSegment(trace, 'mutex_wait', { ...wait, stop: 8000 }), null)
  })

  it('is the slice itself, and none for points without one', () => {
    assert.equal(plotPointSegment(trace, 'exec', segs[1]), segs[1])
    assert.equal(plotPointSegment(trace, 'interval', { start: 1, end: 2 }), null)
    assert.equal(plotPointSegment(trace, 'tick', null), null)
  })
})
