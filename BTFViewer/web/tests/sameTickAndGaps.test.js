import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { describe, it } from 'node:test'
import { fileURLToPath } from 'node:url'

import { parseBtf } from '../src/parser/btfParser.js'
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
