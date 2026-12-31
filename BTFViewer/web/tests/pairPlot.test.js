import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import {
  PAIR_BOUNCE_POINT_COLOR,
  buildCorePairRows,
  buildCorridorInspectorModel,
  lockBounceKey,
  pairBouncePrefer,
  pairGapPlotPoints,
  pairPlotKey,
  pairRatePlotPoints,
  parsePairPlotKey,
} from '../src/utils/migrationAnalysis.js'

function makeTrace(migrations, bounceNs = []) {
  return {
    migrations,
    syncObjects: new Map(),
    hasSyncObjectInstrumentation: bounceNs.length > 0,
    _lockBounceNs: new Set(migrations.filter(m => bounceNs.includes(m.ns)).map(lockBounceKey)),
  }
}

describe('pair plot key', () => {
  it('round-trips from/to cores', () => {
    const key = pairPlotKey('Core_5', 'Core_7')
    assert.deepEqual(parsePairPlotKey(key), { fromCore: 'Core_5', toCore: 'Core_7' })
  })
})

describe('pairGapPlotPoints', () => {
  it('filters directed pair and colors bounce samples', () => {
    const migs = [
      { ns: 100, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 10 },
      { ns: 200, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 30 },
      { ns: 300, fromCore: 'Core_1', toCore: 'Core_0', gapNs: 50 },
      { ns: 400, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 0 },
    ]
    const pts = pairGapPlotPoints(makeTrace(migs, [200]), 'Core_0', 'Core_1')
    assert.equal(pts.length, 2)
    assert.equal(pts[0].xNs, 100)
    assert.equal(pts[0].fillColor, undefined)
    assert.equal(pts[1].xNs, 200)
    assert.equal(pts[1].fillColor, PAIR_BOUNCE_POINT_COLOR)
  })
})

describe('buildCorePairRows', () => {
  // Both tasks change cores at 110 and 210; the mutex is taken on Core_0 and given on Core_1.
  const text = takeAt => [
    '#version 2.2.0', '#timeScale us',
    '0,Core_0,0,T,A[1],0,resume,', '0,Core_1,0,T,B[2],0,resume,',
    ...(takeAt < 100 ? [`${takeAt},Core_0,0,STI,mutex,0,trigger,take 0x10`] : []),
    '100,Core_0,0,T,A[1],0,preempt,', '100,Core_1,0,T,B[2],0,preempt,',
    ...(takeAt > 100 ? [`${takeAt},Core_0,0,STI,mutex,0,trigger,take 0x10`] : []),
    '110,Core_1,0,T,A[1],0,resume,', '110,Core_0,0,T,B[2],0,resume,',
    '200,Core_1,0,T,A[1],0,preempt,', '200,Core_0,0,T,B[2],0,preempt,',
    '210,Core_0,0,T,A[1],0,resume,', '210,Core_1,0,T,B[2],0,resume,',
    '250,Core_1,0,STI,mutex,0,trigger,give 0x10',
    '300,Core_0,0,T,A[1],0,preempt,', '300,Core_1,0,T,B[2],0,preempt,', '',
  ].join('\n')

  it('counts no bounce for a mutex taken while no task was running', async () => {
    const rows = buildCorePairRows(await parseBtf(text(105)))
    assert.deepEqual(rows.map(r => [r.count, r.bounces]), [[2, 0], [2, 0]])
  })

  it('counts the bounces of a known holder', async () => {
    const rows = buildCorePairRows(await parseBtf(text(50)))
    assert.ok(rows.every(r => r.count === 2 && r.bounces > 0))
  })

  it('counts no bounce of another task that migrates at the same time', async () => {
    const trace = await parseBtf(text(50))
    assert.deepEqual(buildCorePairRows(trace).map(r => r.bounces), [1, 1])
    // A moves from Core_0 at 110, B from Core_1.
    assert.deepEqual(pairGapPlotPoints(trace, 'Core_0', 'Core_1').map(p => p.fillColor),
      [PAIR_BOUNCE_POINT_COLOR, undefined])
    const { corridors } = buildCorridorInspectorModel(trace, null, null, { bounceOnly: true, topPct: 100 })
    assert.deepEqual(corridors.map(c => c.tasks.map(t => t.label)), [['A[1]'], ['A[1]']])
  })
})

describe('pairRatePlotPoints', () => {
  it('measures time between consecutive migrations on the same corridor', () => {
    const migs = [
      { ns: 100, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 1 },
      { ns: 150, fromCore: 'Core_1', toCore: 'Core_0', gapNs: 1 },
      { ns: 250, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 1 },
      { ns: 400, fromCore: 'Core_0', toCore: 'Core_1', gapNs: 1 },
    ]
    const pts = pairRatePlotPoints(makeTrace(migs, [400]), 'Core_0', 'Core_1')
    assert.deepEqual(pts.map(p => [p.xNs, p.yValue]), [[250, 150], [400, 150]])
    assert.equal(pts[1].fillColor, PAIR_BOUNCE_POINT_COLOR)
  })
})

describe('pairBouncePrefer', () => {
  it('is true when bounce share is elevated', () => {
    const migs = Array.from({ length: 8 }, (_, i) => ({
      ns: 100 + i * 10,
      fromCore: 'Core_0',
      toCore: 'Core_1',
      gapNs: 5,
    }))
    const bounce = migs.slice(0, 3).map(m => m.ns)
    assert.equal(pairBouncePrefer(makeTrace(migs, bounce), 'Core_0', 'Core_1'), true)
    assert.equal(pairBouncePrefer(makeTrace(migs, []), 'Core_0', 'Core_1'), false)
  })
})
