import test from 'node:test'
import assert from 'node:assert/strict'
import { parseBtf } from '../src/parser/btfParser.js'
import {
  formatInterruptLatencyNs,
  formatInterruptLatencyRejected,
  interruptLatencyPlotPoints,
  interruptLatencyRejectedCount,
  interruptLatencyRows,
  interruptLatencySummary,
  irqLatencyPlotKey,
  parseIrqLatencyPlotKey,
} from '../src/utils/irqLatency.js'
import { queryRawMetric } from '../src/utils/aiTools.js'
import { findingCategory } from '../src/utils/findingsTriage.js'
import { recommendSymptomFromFinding } from '../src/utils/statsSymptomLanding.js'

// Shared desktop↔web parity fixture: tests/test_irq_latency_stats.py uses the
// same cases and expected values. Change both together.
const IRQ_FORMAT_PARITY = [
  [0.5, '1 ns'], [2.5, '3 ns'], [999.5, '1000 ns'], [1125, '1.13 us'],
  [2950, '2.95 us'], [1_234_567, '1.235 ms'], [NaN, '—'],
]
const IRQ_ROW_KEYS = [
  'core', 'irq', 'count', 'min_ns', 'avg_ns', 'p50_ns', 'p95_ns', 'p99_ns',
  'max_ns', 'jitter_ns', 'worst_time', 'hz',
]
const IRQ_SUMMARY_KEYS = [
  'groups', 'samples', 'worst_core', 'worst_irq', 'worst_max_ns',
  'worst_p99_ns', 'worst_jitter_ns', 'worst_time', 'min_ns',
]
const IRQ_FINDING = {
  id: 'irq_latency',
  title: 'Interrupt latency tail',
  text: 'This is deadline-to-handler lateness; p99 jitter is high.',
}

test('interrupt latency format rounds half-up like desktop', () => {
  for (const [ns, text] of IRQ_FORMAT_PARITY) assert.equal(formatInterruptLatencyNs(ns), text)
})

test('interrupt latency AI payload keys match desktop', () => {
  const trace = {
    stiEvents: [{ time: 10, core: 'Core_0', target: 'interrupt_latency', event: 'trigger', note: 'irq:7 ticks:3 hz:20000000' }],
  }
  const { data } = queryRawMetric(trace, '*', 'irq\tlatency')
  assert.deepEqual(Object.keys(data.groups[0]), IRQ_ROW_KEYS)
  assert.deepEqual(Object.keys(data.summary), IRQ_SUMMARY_KEYS)
})

test('interrupt latency finding routes by id, not wording', () => {
  assert.equal(findingCategory(IRQ_FINDING), 'general')
  assert.equal(recommendSymptomFromFinding(IRQ_FINDING), 'unknown')
  for (const id of ['tick_health', 'missed_ticks']) {
    assert.equal(recommendSymptomFromFinding({ id, title: 'Estimated missed ticks' }), 'unknown')
  }
})

test('interrupt latency rows group by core and keep zero samples', () => {
  const trace = {
    stiEvents: [
      { time: 10, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:0 hz:20000000' },
      { time: 20, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:59 hz:20000000' },
      { time: 30, core: 'Core_1', target: 'interrupt_latency', note: 'irq:7 ticks:100 hz:20000000' },
      { time: 40, core: 'Core_0', target: 'TICK', note: 'irq:7 ticks:4 hz:20000000' },
      { time: 45, core: 'Core_0', target: 'interrupt_latency', note: 'not a sample' },
    ],
  }
  const rows = interruptLatencyRows(trace)
  assert.deepEqual(rows.map(r => [r.core, r.irq, r.count]), [
    ['Core_0', 7, 2],
    ['Core_1', 7, 1],
  ])
  assert.equal(rows[0].minNs, 0)
  assert.equal(rows[0].maxNs, 2950)
  assert.equal(rows[0].worstTime, 20)
  assert.equal(formatInterruptLatencyNs(2950), '2.95 us')
  assert.equal(formatInterruptLatencyNs(59), '59 ns')
  const scoped = interruptLatencyRows(trace, 25, 40)
  assert.equal(scoped.length, 1)
  assert.equal(scoped[0].core, 'Core_1')
  const summary = interruptLatencySummary(rows)
  assert.equal(summary.samples, 3)
  assert.equal(summary.worstCore, 'Core_1')
  assert.equal(interruptLatencyRejectedCount(trace), 1)
  assert.equal(
    formatInterruptLatencyRejected(1),
    'Warning: 1 malformed interrupt latency row excluded.',
  )
  const oversized = {
    stiEvents: [
      { time: 10, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:9999999999 hz:20000000' },
      { time: 20, core: 'Core_128', target: 'interrupt_latency', note: 'irq:7 ticks:12 hz:20000000' },
      { time: 30, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:12 hz:20000000 extra' },
    ],
  }
  assert.deepEqual(interruptLatencyRows(oversized), [])
  assert.equal(interruptLatencyRejectedCount(oversized), 3)
})

test('interrupt latency plot points convert nanoseconds to the trace scale', () => {
  const trace = {
    timeScale: 'us',
    stiEvents: [
      { time: 10, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:0 hz:20000000' },
      { time: 20, core: 'Core_0', target: 'interrupt_latency', note: 'irq:7 ticks:59 hz:20000000' },
      { time: 30, core: 'Core_1', target: 'interrupt_latency', note: 'irq:7 ticks:100 hz:20000000' },
    ],
  }
  assert.deepEqual(parseIrqLatencyPlotKey(irqLatencyPlotKey('Core_0', 7)), { core: 'Core_0', irq: 7 })
  const points = interruptLatencyPlotPoints(trace, 'Core_0', 7)
  assert.deepEqual(points.map(p => p.xNs), [10, 20])
  assert.equal(points[0].yValue, 0)
  assert.equal(points[1].yValue, 2.95)
  const scoped = interruptLatencyPlotPoints(trace, 'Core_0', 7, 15, 25)
  assert.equal(scoped.length, 1)
  assert.equal(scoped[0].xNs, 20)
})

test('parser keeps extra note fields and rejects them', async () => {
  const text = [
    '#version 2.2.0',
    '#timeScale ns',
    '0,Core_0,0,C,Core_0,0,set_frequency,20000000',
    '100,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20000000',
    '200,Core_0,0,STI,interrupt_latency,0,trigger,irq:7 ticks:12 hz:20000000,extra',
    '300,Core_0,0,T,IDLE0[0],0,resume,',
    '400,Core_0,0,T,IDLE0[0],0,preempt,',
    '',
  ].join('\n')
  const trace = await parseBtf(text)
  const notes = (trace.stiEvents || [])
    .filter(ev => ev.target === 'interrupt_latency')
    .map(ev => ev.note)
  assert.deepEqual(notes, [
    'irq:7 ticks:12 hz:20000000',
    'irq:7 ticks:12 hz:20000000,extra',
  ])
  const rows = interruptLatencyRows(trace)
  assert.deepEqual(rows.map(r => [r.core, r.irq, r.count]), [['Core_0', 7, 1]])
  assert.equal(interruptLatencyRejectedCount(trace), 1)
})
