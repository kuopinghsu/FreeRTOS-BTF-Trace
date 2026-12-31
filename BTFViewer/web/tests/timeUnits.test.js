import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { marksFromCsv, marksToCsv } from '../src/utils/marksCsv.js'
import { buildPerfettoChromeEvents, toTraceUs } from '../src/utils/perfettoExport.js'
import { cursorDeltaFrequency } from '../src/utils/cursorAnalysis.js'
import { corridorShortDwellThreshold, formatMigrationRate, summarizeMigrations } from '../src/utils/migrationAnalysis.js'
import { schedLoadOverTimeRows, switchReasonRows } from '../src/utils/schedulingLoad.js'
import { commonTimeScale, formatTime } from '../src/utils/timeFormat.js'
import { buildAllCompareTables, buildCompareHtml, crossTraceTrends } from '../src/utils/traceCompare.js'

// One second in ms: A runs, is preempted by B, and moves to the other core.
const EVENTS = [
  [0, 'Core_0', 'A[1]', 'resume'], [10, 'Core_0', 'A[1]', 'preempt'],
  [10, 'Core_0', 'B[2]', 'resume'], [20, 'Core_0', 'B[2]', 'preempt'],
  [20, 'Core_0', 'A[1]', 'resume'], [30, 'Core_0', 'A[1]', 'preempt'],
  [50, 'Core_1', 'A[1]', 'resume'], [60, 'Core_1', 'A[1]', 'preempt'],
  [60, 'Core_1', 'IDLE1[3]', 'resume'], [1000, 'Core_1', 'IDLE1[3]', 'preempt'],
]

const trace = (unit, perMs = 1) => parseBtf([
  '#version 2.2.0', `#timeScale ${unit}`,
  ...EVENTS.map(([at, core, task, event]) => `${at * perMs},${core},0,T,${task},0,${event},`), '',
].join('\n'))

describe('the unit of a trace', () => {
  it('reads other spellings of us', async () => {
    for (const text of ['us', 'US', '\u00b5s', '\u03bcs']) {
      assert.equal((await trace(text, 1000)).timeScale, 'us', text)
    }
  })

  it('knows ps, and keeps an unknown unit as it is', async () => {
    const t = await trace('ps')
    assert.equal(t.timeScale, 'ps')
    assert.equal(formatTime(1500, t.timeScale), '1.500 ns')
    assert.equal(toTraceUs(2_000_000, 'ps'), 2)
    assert.equal((await trace('ticks')).timeScale, 'ticks')
  })

  it('reads marks of another unit', () => {
    const csv = marksToCsv([{ type: 'bookmark', ns: 3_000_000, label: 'x' }], 'ps', 3)
    assert.equal(marksFromCsv(csv, 'us')[0].ns, 3)
  })
})

describe('comparing traces', () => {
  it('shows rates per second', async () => {
    for (const [unit, perMs] of [['ms', 1], ['us', 1000], ['ns', 1_000_000]]) {
      const t = await trace(unit, perMs)
      const rows = Object.fromEntries(buildAllCompareTables(t, t).summary.map(r => [r.label ?? r.metric, r]))
      assert.equal(rows.Span.a, '1 s')
      assert.equal(rows['Context switches /s'].a, `${rows['Context switches'].a}.00/s`)
      assert.equal(rows['Migrations /s'].a, '1.00/s')
      // B for 10 ms, and 20 ms until A runs on the other core.
      assert.equal(rows['Blocking time /s'].a, '30 ms/s')
    }
  })

  it('shows two units as one', async () => {
    const us = await trace('us', 1000)
    const ms = await trace('ms')
    const want = buildAllCompareTables(us, us)
    for (const [a, b] of [[us, ms], [ms, us]]) {
      const got = buildAllCompareTables(a, b)
      for (const name of ['summary', 'execution', 'blocking', 'interArrival', 'preemption',
        'response', 'mutex_block', 'evidence']) {
        assert.deepEqual(got[name], want[name], `${name} with ${a.timeScale} first`)
      }
      assert.equal(got.shape.span_a_ns, got.shape.span_b_ns)
    }
  })

  it('names the unit of the raw times in the report', async () => {
    const report = (a, b) => buildCompareHtml('a', 'b', false, buildAllCompareTables(a, b))
    const us = await trace('us', 1000)
    const ns = await trace('ns', 1_000_000)
    assert.match(report(us, us), /Timing values are us\./)
    assert.match(report(ns, ns), /Timing values are ns\./)
    assert.match(report(us, await trace('ms')), /Timing values are us\./)
  })

  it('shows the spans of all tabs in one unit', () => {
    const rows = crossTraceTrends([
      { name: 'a', snap: { spanNs: 5, timeScale: 'ms' } },
      { name: 'b', snap: { spanNs: 700, timeScale: 'us' } },
      { name: 'c', snap: { spanNs: null } },
    ])
    assert.deepEqual(rows.map(r => r.spanNs), [5_000_000, 700_000, null])
    assert.deepEqual(commonTimeScale('ms', 'us'), { scale: 'us', ka: 1000, kb: 1 })
  })
})

describe('rates per second', () => {
  it('are the same for a trace in ps', async () => {
    const rates = async (unit, perMs) => {
      const t = await trace(unit, perMs)
      const events = [{ kind: 'exec', core: 'Core_0', start: 0, stop: 30 * perMs }]
      return [
        switchReasonRows(t).map(r => r.preemptRate.toFixed(6)),
        schedLoadOverTimeRows(t, events).map(r => r.ctxPerS.toFixed(6)),
        summarizeMigrations(t).rateLabel,
        formatMigrationRate(2, 40 * perMs, 0, unit).ratePerS.toFixed(6),
        cursorDeltaFrequency(20 * perMs, unit),
        corridorShortDwellThreshold(unit) / perMs,
      ]
    }
    const ns = await rates('ns', 1e6)
    assert.equal(ns[4], '50.0 Hz')
    assert.ok(ns[0].some(Number) && ns[1].some(Number))
    assert.deepEqual(await rates('ps', 1e9), ns)
  })
})

describe('Perfetto export', () => {
  it('gives migration gaps in ns', async () => {
    const events = buildPerfettoChromeEvents(await trace('us', 1000))
    assert.deepEqual(events.filter(e => e.name === 'migrate').map(e => e.args.gap_ns), [20_000_000])
  })
})
