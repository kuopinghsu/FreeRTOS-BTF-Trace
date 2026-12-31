import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { describe, it } from 'node:test'
import { fileURLToPath } from 'node:url'

import { parseBtf } from '../src/parser/btfParser.js'
import { bisectLeft, bisectRight } from '../src/utils/bisect.js'
import { decompressBtfBytes } from '../src/utils/btfLoad.js'
import { taskMergeKey } from '../src/utils/colors.js'
import { priorityStatsRows } from '../src/utils/priorityAnalysis.js'
import { classifyOffCpuGaps, collectPreemptionEvents } from '../src/utils/statsAnalysis.js'

const EXAMPLE = join(dirname(fileURLToPath(import.meta.url)), '../../../tracedata/example-2cores.btf.gz')

const trace = (...lines) => parseBtf(['#timeScale us', ...lines, ''].join('\n'))

/** One core: [task, start, end] as lines. */
const runs = (...list) => list.flatMap(([task, start, end]) => [
  `${start},Core_0,0,T,${task},0,resume,`, `${end},Core_0,0,T,${task},0,preempt,`])

describe('preemptions', () => {
  it('counts every task of the gap', async () => {
    const t = await trace(...runs(['V[1]', 0, 100], ['A[2]', 100, 200], ['B[3]', 200, 300],
      ['IDLE0[4]', 300, 1400], ['V[1]', 1400, 1500]))
    assert.deepEqual(collectPreemptionEvents(t).map(e => [e.preemptor, e.timeNs, e.durationNs]),
      [['A[2]', 100, 100], ['B[3]', 200, 100]])
    assert.deepEqual(classifyOffCpuGaps(t).get(taskMergeKey('V[1]')), [[1300, 'preempted', 1400]])
  })

  it('finds none in a gap with IDLE only', async () => {
    const t = await trace(...runs(['A[2]', 0, 100], ['V[1]', 100, 200], ['IDLE0[4]', 200, 900],
      ['V[1]', 900, 1000]))
    assert.deepEqual(collectPreemptionEvents(t), [])
    assert.deepEqual(classifyOffCpuGaps(t).get(taskMergeKey('V[1]')), [[700, 'period_wait', 900]])
  })
})

it('names a task with a hex id that ran within one tick as in the trace', async () => {
  const t = await trace(...runs(['A[1]', 0, 100]), '100,Core_0,0,T,[0/0x10]Hex,0,resume,',
    '100,Core_0,0,STI,mutex,0,trigger,take 0x20', '100,Core_0,0,T,[0/0x10]Hex,0,preempt,',
    ...runs(['A[1]', 100, 200]))
  assert.deepEqual(t.syncIssues.map(i => i.taskLabel), ['Hex[0x10]'])
})

describe('events of one tick stay as in the file', () => {
  it('pairs intervals without a gap', async () => {
    const lines = runs(['A[1]', 0, 400])
    for (let i = 0; i < 3; i++) {
      lines.push(`${i * 100},Core_0,0,STI,interval_start,0,trigger,1 tid:1`,
        `${(i + 1) * 100},Core_0,0,STI,interval_stop,0,trigger,1 tid:1`)
    }
    // Within one tick.
    lines.push('350,Core_0,0,STI,interval_start,0,trigger,1 tid:1',
      '350,Core_0,0,STI,interval_stop,0,trigger,1 tid:1')
    const t = await trace(...lines)
    assert.deepEqual(t.intervalInstances.map(i => [i.startNs, i.stopNs]),
      [[0, 100], [100, 200], [200, 300], [350, 350]])
  })

  it('pairs a take and its give', async () => {
    const t = await trace(...runs(['A[1]', 0, 400]), ...[
      [10, 'create'], [10, 'give'], [50, 'take'], [50, 'give'], [60, 'take'], [90, 'give'],
    ].map(([at, what]) => `${at},Core_0,0,STI,mutex,0,trigger,${what} 0x10`))
    assert.deepEqual(t.syncIssues, [])
    assert.deepEqual([...t.syncObjects.values()][0].holds.map(h => h.durationNs), [0, 30])
  })
})

describe('a task switched off and on within one tick', () => {
  const spans = (t, task) => [...(t.segByMergeKey.get(taskMergeKey(task)) || [])]
    .map(s => [s.start, s.end, s.core])

  it('keeps the run that starts in the tick of its preemption', async () => {
    const t = await trace(
      '0,Core_0,0,T,W[1],0,resume,', '100,Core_0,0,T,W[1],0,preempt,',
      '100,Core_0,0,T,Short[2],0,resume,', '100,Core_0,0,T,Short[2],0,preempt,',
      '100,Core_0,0,T,W[1],0,resume,', '900,Core_0,0,T,W[1],0,preempt,',
      ...runs(['IDLE0[3]', 900, 1000]))
    assert.deepEqual(spans(t, 'W[1]'), [[0, 100, 'Core_0'], [100, 900, 'Core_0']])
    assert.deepEqual(spans(t, 'Short[2]'), [])
    assert.equal(Math.round(t.coreUtilPct.Core_0), 90)
  })

  it('keeps the run on another core, in either order of the lines', async () => {
    const stop = '100,Core_1,0,T,W[1],0,preempt,'
    const go = '100,Core_0,0,T,W[1],0,resume,'
    for (const lines of [[stop, go], [go, stop]]) {
      const t = await trace('0,Core_1,0,T,W[1],0,resume,', ...lines, '300,Core_0,0,T,W[1],0,preempt,')
      assert.deepEqual(spans(t, 'W[1]'), [[0, 100, 'Core_1'], [100, 300, 'Core_0']], lines[0])
    }
  })

  it('ends a run within one tick', async () => {
    const t = await trace(...runs(['A[1]', 0, 100], ['B[2]', 100, 100], ['A[1]', 200, 400]))
    assert.deepEqual(spans(t, 'B[2]'), [])
    assert.deepEqual(spans(t, 'A[1]'), [[0, 100, 'Core_0'], [200, 400, 'Core_0']])
  })
})

describe('STI rows that are not in time order', () => {
  it('are sorted, those of one tick as in the file', async () => {
    const lines = runs(['W[1]', 0, 1000])
    for (const core of [0, 1]) {
      for (let at = 0; at < 1000; at += 10) lines.push(`${at + core},Core_${core},0,STI,mark,0,trigger,n${core}`)
    }
    lines.push('500,Core_0,0,STI,mark,0,trigger,last')
    const t = await trace(...lines)
    const events = t.stiEventsByTarget.get('mark')
    const starts = [...t.stiStartsByTarget.get('mark')]
    assert.equal(events.length, 201)
    assert.deepEqual(starts, [...starts].sort((a, b) => a - b))
    assert.deepEqual(starts, events.map(e => e.time))
    assert.equal(bisectRight(starts, 150) - bisectLeft(starts, 100), 11)
    assert.deepEqual(events.filter(e => e.time === 500).map(e => e.note), ['n0', 'last'])
  })
})

describe('priority inversion', () => {
  it('counts only the time between the cursors', async () => {
    const t = await parseBtf(decompressBtfBytes(new Uint8Array(readFileSync(EXAMPLE)), 'example-2cores.btf.gz'))
    assert.ok(Math.max(...priorityStatsRows(t).map(r => r.invertTotalNs)) > 100)
    for (const ep of t.priorityEpisodes) {
      for (const row of priorityStatsRows(t, ep.startNs, ep.startNs + 10)) {
        assert.ok(row.invertTotalNs <= 10)
        assert.ok(row.invertTotalNs <= row.totalBoostNs)
      }
    }
  })
})
