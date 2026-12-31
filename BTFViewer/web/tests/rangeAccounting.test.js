/** CPU time, mutex waits and preemptors when a cursor range cuts the slices, long slices in
 *  the zoomed-out timeline, and the largest changes in the Trace Compare summary.
 *  The cases of tests/test_ux_range_accounting.py and SliceSummaryTest in test_visible_parts.py. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { finalizeTraceStorage } from '../src/parser/segStore.js'
import { initWasmAccel } from '../src/renderer/wasmAccel.js'
import { decompressBtfBytes } from '../src/utils/btfLoad.js'
import { taskMergeKey } from '../src/utils/colors.js'
import { schedLoadOverTimeRows } from '../src/utils/schedulingLoad.js'
import { collectPreemptionEvents } from '../src/utils/statsAnalysis.js'
import { incidentOverlayTimes } from '../src/utils/incidentOverlay.js'
import {
  compareAnalysisTables,
  compareNotableChanges,
  compareP99DeltaChartSvg,
  compareSummaryChangeBarRows,
  compareSummaryChangeBarsSvg,
  compareSummaryDecisionHtml,
  compareSummaryStrip,
  coreUtilOverTime,
  criticalPathRows,
  detectTimelineAnomalies,
  harvestCpuSlices,
  harvestUxEvents,
  healthInputsFromEvents,
  mutexBlockingTable,
  mutexWaitsInRange,
  preemptionMatrix,
  preemptionPairs,
  prepareUxEvents,
  taskCoreMatrix,
} from '../src/utils/uxExplore.js'

const trace = lines => parseBtf(['#version 2.2.0', '#timeScale us', ...lines, ''].join('\n'))

// Long runs 10-20000 on Core_0 and 21000 to the end; Short has whole slices.
const CUT_TRACE = [
  '10,Core_0,0,T,Long[1],0,resume,',
  '6000,Core_1,0,T,Short[2],0,resume,',
  '7000,Core_1,0,T,Short[2],0,preempt,',
  '20000,Core_0,0,T,Long[1],0,preempt,',
  '21000,Core_0,0,T,Long[1],0,resume,',
  '22000,Core_1,0,T,Short[2],0,resume,',
  '23000,Core_1,0,T,Short[2],0,preempt,',
  '30000,Core_1,0,STI,tick,0,trigger,end',
]

// V leaves Core_0 at 100 for A, and resumes on Core_1, where B ran meanwhile.
const MIGRATE_TRACE = [
  '0,Core_0,0,T,V[1],0,resume,',
  '0,Core_1,0,T,B[3],0,resume,',
  '100,Core_0,0,T,V[1],0,preempt,',
  '100,Core_0,0,T,A[2],0,resume,',
  '200,Core_1,0,T,B[3],0,preempt,',
  '200,Core_1,0,T,V[1],0,resume,',
  '300,Core_1,0,T,V[1],0,preempt,',
  '400,Core_0,0,T,A[2],0,preempt,',
]

describe('CPU time in a range', () => {
  it('counts the slices that the range cuts', async () => {
    const t = await trace(CUT_TRACE)
    const cores = ['Core_0', 'Core_1']
    const [lo, hi] = [5000, 19000]
    const events = harvestUxEvents(t, lo, hi)
    const cpu = harvestCpuSlices(t, lo, hi, events)
    assert.deepEqual(cpu.map(e => [e.task, e.start, e.stop]),
      [['Long[1]', 5000, 19000], ['Short[2]', 6000, 7000]])
    assert.deepEqual(harvestCpuSlices(t, lo, hi), cpu)
    for (const row of coreUtilOverTime(cpu, cores, lo, hi).bins) assert.equal(row.cells.Core_0.pct, 100)
    for (const row of schedLoadOverTimeRows(t, cpu, lo, hi)) assert.equal(row.busiestCore, 'Core_0')
    const [first] = taskCoreMatrix(cpu, cores, hi - lo).rows
    assert.equal(first.task, 'Long[1]')
    assert.equal(first.cells.Core_0.pct_span, 100)
    // Durations stay samples of whole slices.
    assert.deepEqual(events.filter(e => e.kind === 'exec').map(e => e.task), ['Short[2]'])
    const health = new Map(healthInputsFromEvents(events, hi - lo, [], cpu).map(r => [r.task, r]))
    assert.equal(health.get('Long[1]').cpu_pct, 100)
    assert.equal(health.get('Long[1]').exec_n, 0)
    assert.equal(health.get('Short[2]').exec_n, 1)
  })

  it('counts the slice still running at the trace end', async () => {
    const t = await trace(CUT_TRACE)
    assert.ok(t.openAtEndTasks.size)
    const total = {}
    for (const e of harvestCpuSlices(t)) total[e.task] = (total[e.task] || 0) + e.duration
    assert.deepEqual(total, { 'Long[1]': 19990 + t.timeMax - 21000, 'Short[2]': 2000 })
  })

  it('is what the panel and the report show', () => {
    const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
    assert.match(panel, /coreUtilOverTime\(\s*cpuSlices\.value/)
    assert.match(panel, /taskCoreMatrix\(cpuSlices\.value/)
    assert.match(panel, /healthInputsFromEvents\(uxEvents\.value, statsSpanNs\.value, dead, cpuSlices\.value\)/)
    assert.equal(panel.match(/schedLoadOverTimeRows\(tr, (?:cpuSlices\.value|harvestCpuSlices\(tr, lo, hi\)),/g).length, 2)
  })
})

describe('timeline anomalies in a range', () => {
  it('have a core that one long slice keeps busy', async () => {
    const t = await trace(CUT_TRACE)
    const [lo, hi] = [5000, 19000]
    const events = harvestUxEvents(t, lo, hi)
    const args = [null, null, 'us', harvestCpuSlices(t, lo, hi, events), lo, hi]
    const busy = detectTimelineAnomalies(events, null, ...args).filter(e => e.kind === 'cpu')
    assert.deepEqual([...new Set(busy.map(e => e.task))], ['Core_0'])
    assert.equal(busy[0].reason, 'CPU Core_0 utilization spike 100%')
    assert.deepEqual([Math.min(...busy.map(e => e.start)), Math.max(...busy.map(e => e.stop))], [lo, hi])
    assert.ok(incidentOverlayTimes([], events, ...args).includes(lo))
    // Trace Compare lists it as a pattern of both traces.
    const { shared_patterns: shared } = compareAnalysisTables(t, t, lo, hi, lo, hi, null, null)
    assert.ok(shared.some(r => /Core_0/.test(JSON.stringify(r))))
  })

  it('are what the panel and the timeline show', () => {
    const read = name => readFileSync(new URL(`../src/${name}`, import.meta.url), 'utf8')
    assert.match(read('components/StatisticsPanel.vue'),
      /detectTimelineAnomalies\([^;]*?cpuSlices\.value, statsRange\.value\?\.lo \?\? null, statsRange\.value\?\.hi \?\? null,\n\)/)
    assert.match(read('App.vue'), /return incidentOverlayTimes\([^;]*?harvestCpuSlices\(tr, range\?\.lo/)
  })
})

describe('Mutex Blocking', () => {
  it('lists every pair in the export', () => {
    const waits = Array.from({ length: 70 }, (_, i) => (
      { waiter: 'High[2]', waiter_mk: 'High[2]', object: `m${i}`, owner: 'Low[1]', duration: 5 }))
    assert.equal(mutexBlockingTable(waits).length, 24)
    assert.equal(mutexBlockingTable(waits, null).length, 70)
    const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
    assert.match(panel, /const rows = allMutexBlockRows\.value\n/)
    assert.match(panel, /mutexBlockingTable\(mutexWaitRows\.value, null\)/)
  })
})

describe('preemptors', () => {
  it('are counted like the Preemption Chain in a range', async () => {
    const lines = []
    for (let i = 0; i < 8; i++) {
      const task = ['V[1]', 'A[2]'][i % 2]
      lines.push(`${i * 100},Core_0,0,T,${task},0,resume,`, `${i * 100 + 100},Core_0,0,T,${task},0,preempt,`)
    }
    const t = await trace(lines)
    const plain = { ...t, uxEventsFull: null, ux_events_full: null }
    prepareUxEvents(t)
    // The whole trace; V's slice 0-100 cut; its slice 600-700 cut as well.
    for (const [lo, hi, gaps] of [[0, 800, 3], [50, 800, 2], [50, 650, 1]]) {
      const events = harvestUxEvents(t, lo, hi)
      const pairs = preemptionPairs(events).filter(p => p.victim === 'V[1]')
      const chain = collectPreemptionEvents(t, lo, hi).filter(e => e.mk === pairs[0].victim_mk)
      assert.equal(pairs.length, gaps)
      assert.equal(chain.length, gaps)
      // An interval counts with both starts in the range, also with a cut slice.
      const slices = list => list.filter(e => ['exec', 'block', 'inter'].includes(e.kind))
      assert.deepEqual(slices(events), slices(harvestUxEvents(plain, lo, hi)))
    }
  })

  it('in Critical Path are those of the core the task left', () => {
    const exec = (task, core, start, stop) => (
      { kind: 'exec', task, mk: task, core, start, stop, duration: stop - start })
    const events = [
      exec('A[1]', 'Core_0', 0, 1000), exec('Hog[2]', 'Core_0', 1000, 9000),
      exec('Other[3]', 'Core_1', 500, 9000), exec('A[1]', 'Core_1', 9000, 9500),
      { kind: 'block', task: 'A[1]', mk: 'A[1]', start: 1000, stop: 9000, duration: 8000, core: 'Core_1', prev_core: 'Core_0' },
    ]
    const row = criticalPathRows(events).find(r => r.mk === 'A[1]')
    assert.deepEqual([row.exec_ns, row.preempt_ns, row.preempt_ev.task, row.preempt_ev.core], [500, 8000, 'Hog[2]', 'Core_0'])
  })

  it('ran on the core the victim left', async () => {
    const t = await trace(MIGRATE_TRACE)
    const pairs = preemptionPairs(harvestUxEvents(t)).filter(p => p.victim === 'V[1]')
    assert.deepEqual(pairs.map(p => [p.preemptor, p.core, p.duration]), [['A[2]', 'Core_0', 100]])
  })

  it('are none when nothing ran on the known core', () => {
    const block = { kind: 'block', task: 'V[1]', mk: 'V[1]', start: 0, stop: 50, core: 'Core_1', prev_core: 'Core_0' }
    const other = { kind: 'exec', task: 'B[3]', mk: 'B[3]', start: 0, stop: 50, core: 'Core_1' }
    assert.deepEqual(preemptionPairs([block, other]), [])
  })

  it('agree with the Preemption Chain', async () => {
    const gz = readFileSync(new URL('../../../tracedata/example-4cores.btf.gz', import.meta.url))
    const t = await parseBtf(decompressBtfBytes(new Uint8Array(gz), 'example-4cores.btf.gz'))
    const sums = (rows) => {
      const out = new Map()
      for (const [victim, preemptor, duration] of rows) {
        const key = `${victim}|${preemptor}`
        const [count, total] = out.get(key) || [0, 0]
        out.set(key, [count + 1, total + duration])
      }
      return new Map([...out].sort())
    }
    const matrix = sums(preemptionPairs(harvestUxEvents(t)).map(p => [p.victim_mk, p.preemptor, p.duration]))
    assert.ok(matrix.size > 10)
    assert.deepEqual(matrix, sums(collectPreemptionEvents(t).map(e => [e.mk, e.preemptor, e.durationNs])))
  })

  it('have the whole longest overlap in the matrix cell', () => {
    const pair = (start, stop) => ({
      victim: 'V', victim_mk: 'V', preemptor: 'P', preemptor_mk: 'P', start, stop, duration: stop - start, jump_ns: start,
    })
    const cell = preemptionMatrix([pair(10, 20), pair(100, 400), pair(500, 510)]).cells['V|P']
    assert.deepEqual([cell.start, cell.stop, cell.count], [100, 400, 3])
  })
})

describe('mutex waits in a range', () => {
  const hold = (task, start, stop) => ({ holderLabel: task, holderMk: task, startNs: start, stopNs: stop })
  const t = { timeScale: 'ns', syncObjects: new Map([['m', {
    kind: 'mutex', key: 'm', holds: [hold('L[1]', 0, 10_000_000), hold('H[2]', 10_000_000, 10_000_500)],
  }]]) }

  it('are cut to it', () => {
    assert.deepEqual(mutexWaitsInRange(t).map(w => w.duration), [10_000_000])
    // The handoff inside the range, and after it.
    for (const [lo, hi, start, stop] of [
      [9_999_000, 10_001_000, 9_999_000, 10_000_000], [4_000, 6_000, 4_000, 6_000]]) {
      assert.deepEqual(mutexWaitsInRange(t, lo, hi).map(w => [w.start, w.stop, w.duration, w.jump_ns]),
        [[start, stop, stop - start, start]])
    }
    assert.deepEqual(mutexWaitsInRange(t, 10_000_000, 10_001_000), [])
  })
})

describe('slices of the zoomed-out timeline', () => {
  it('keep a long one after a short one', async () => {
    const lines = []
    const run = (start, end) => lines.push(
      `${start},Core_0,0,T,W[1],0,resume,`, `${end},Core_0,0,T,W[1],0,preempt,`)
    for (let i = 0; i < 6000; i++) run(i * 100, i * 100 + 50)
    // Interrupted right after its start, then a quarter of the trace long.
    run(600_000, 600_001)
    run(600_002, 800_000)
    const mk = taskMergeKey('W[1]')
    for (const wasm of [false, true]) {
      if (wasm) assert.equal(await initWasmAccel(), true)
      const t = finalizeTraceStorage(await trace(lines))
      const [raw] = t.coreTaskSegLod.get('Core_0').keys()
      const lists = {
        task: [t.segLodByMergeKey.get(mk), t.segLodStartsByMergeKey.get(mk)],
        'task, small': [t.segLodUltraByMergeKey.get(mk), t.segLodUltraStartsByMergeKey.get(mk)],
        core: [t.coreSegLod.get('Core_0'), t.coreSegLodStarts.get('Core_0')],
        'core, small': [t.coreSegLodUltra.get('Core_0'), t.coreSegLodUltraStarts.get('Core_0')],
        'task of a core': [t.coreTaskSegLod.get('Core_0').get(raw), t.coreTaskSegLodStarts.get('Core_0').get(raw)],
        'task of a core, small': [
          t.coreTaskSegLodUltra.get('Core_0').get(raw), t.coreTaskSegLodUltraStarts.get('Core_0').get(raw)],
      }
      for (const [name, [segs, starts]] of Object.entries(lists)) {
        assert.ok(segs.length < 6000, name)
        assert.ok(segs.some(s => s.start === 600_002 && s.end === 800_000), name)
        assert.deepEqual(segs.map(s => s.start), [...starts], name)
        assert.deepEqual([...starts], [...starts].sort((a, b) => a - b), name)
      }
    }
  })
})

describe('Trace Compare summary', () => {
  const TABLES = { summary: [
    ['Blocking time /s', '9 ms', '1 ms', '+8 ms'],
    ['Core gap max', '8 ms', '1 ms', '+7 ms'],
    ['Core gap avg', '7 ms', '1 ms', '+6 ms'],
    ['Mutex blocking (total)', '6 ms', '1 ms', '+5 ms'],
    ['Response P99 (worst task)', '1 ms (A[1])', '2 ms (A[1])', '−1 ms'],
  ] }

  it('names the largest regression behind larger improvements', () => {
    const strip = compareSummaryStrip(TABLES, 4)
    assert.deepEqual(strip.regressions.map(r => r.label), ['Response P99 (worst task)'])
    assert.equal(strip.improvements.length, 4)
    const notable = compareNotableChanges(TABLES, 4)
    assert.equal(notable.investigate.section_id, 'response')
    assert.equal(notable.investigate.task, 'A[1]')
    assert.equal(notable.rows.length, 4)
    assert.match(compareSummaryDecisionHtml(TABLES),
      /Biggest mover<\/span><span[^>]*>Response P99 \(worst task\)/)
  })

  it('has the right percentage for rates below one', () => {
    const [small, large] = compareSummaryChangeBarRows({ summary: [
      ['Migrations /s', '0.10/s', '0.50/s', '−0.40/s'],
      ['Context switches /s', '10/s', '50/s', '−40/s'],
    ] })
    assert.equal(small.rel_pct.toFixed(6), '80.000000')
    assert.equal(large.rel_pct.toFixed(6), '80.000000')
    assert.match(small.change, /\+80\.0%/)
  })

  it('has whole labels at the bars', () => {
    const names = ['Context switches', 'Context switches /s', 'Mutex blocking (total)',
      'Mutex blocking /s', 'Response P99 (worst task)']
    const svg = compareSummaryChangeBarsSvg(names.map(label => ({ label, cand: 0.5, change: 'x' })))
    assert.deepEqual([...svg.matchAll(/cmp-chart-label"[^>]*>([^<]*)</g)].map(m => m[1]), names)
    // The bars and the axis start behind the longest label.
    assert.ok(Number(/x="([\d.]+)" y="34"/.exec(svg)[1]) > 12 + 6 * names.at(-1).length)
    assert.ok(compareP99DeltaChartSvg([{ label: 'N'.repeat(40), cand: 1, change: 'x' }])
      .includes(`>${'N'.repeat(25)}…<`))
  })
})
