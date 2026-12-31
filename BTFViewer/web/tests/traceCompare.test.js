import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import {
  buildCompareCsv,
  buildCompareHtml,
  buildAllCompareTables,
  buildTopTasksCompareRows,
  buildCoreUtilCompareRows,
  buildExecutionCompareRows,
  buildInterArrivalCompareRows,
  buildMigrationCompareRows,
  buildPreemptionCompareRows,
  buildSummaryCompareRows,
  buildSyncCompareRows,
  cursorRangeForCursors,
  coreUtilPctRows,
  execSliceSamples,
  interArrivalSamples,
  ksStatistic,
  summarizeTimeSamples,
  traceSummarySnapshot,
} from '../src/utils/traceCompare.js'
import { buildMigrationIndex } from '../src/utils/migrationAnalysis.js'
import { compareAnalysisTables, compareNotableChanges } from '../src/utils/uxExplore.js'

function makeSeg(task, core, start, end) {
  return { task, core, start, end }
}

/** Minimal fake trace matching Trace Compare inputs. */
function makeTrace({
  timeMin = 0,
  timeMax = 10000,
  timeScale = 'us',
  segments = [],
  tickStiTimes = [],
  stiEvents = [],
  hasSyncObjectInstrumentation = false,
} = {}) {
  const tasks = []
  const taskRepr = new Map()
  const segByMergeKey = new Map()
  const coreSegs = new Map()
  const coreNames = []

  for (const s of segments) {
    const mk = s.task
    if (!segByMergeKey.has(mk)) {
      segByMergeKey.set(mk, [])
      tasks.push(mk)
      taskRepr.set(mk, mk)
    }
    segByMergeKey.get(mk).push(s)
    if (!coreSegs.has(s.core)) {
      coreSegs.set(s.core, [])
      coreNames.push(s.core)
    }
    coreSegs.get(s.core).push(s)
  }
  coreNames.sort((a, b) => {
    const na = a.startsWith('Core_') ? parseInt(a.slice(5), 10) : NaN
    const nb = b.startsWith('Core_') ? parseInt(b.slice(5), 10) : NaN
    if (!Number.isNaN(na) && !Number.isNaN(nb)) return na - nb
    return a.localeCompare(b)
  })
  for (const segs of coreSegs.values()) segs.sort((a, b) => a.start - b.start)
  for (const segs of segByMergeKey.values()) segs.sort((a, b) => a.start - b.start)

  const { migrations, migrationsByMk } = buildMigrationIndex(segByMergeKey)

  return {
    timeMin,
    timeMax,
    timeScale,
    tasks,
    taskRepr,
    segments,
    segByMergeKey,
    coreNames,
    coreSegs,
    stiEvents,
    tickStiTimes,
    migrations,
    migrationsByMk,
    hasSyncObjectInstrumentation,
  }
}

describe('traceCompare helpers', () => {
  it('summarizeTimeSamples returns min/avg/max/p95', () => {
    const s = summarizeTimeSamples([100, 200, 300, 400], 'us')
    assert.ok(s)
    assert.equal(s.count, 4)
    assert.equal(s.minNs, 100)
    assert.equal(s.maxNs, 400)
    assert.equal(s.avgNs, 250)
    assert.ok(typeof s.avg === 'string')
    assert.ok(typeof s.p95 === 'string')
  })

  it('execSliceSamples keeps fully-in-range slices only', () => {
    const segs = [
      makeSeg('Worker[1]', 'Core_0', 0, 100),
      makeSeg('Worker[1]', 'Core_0', 200, 350),
      makeSeg('Worker[1]', 'Core_0', 400, 600),
    ]
    assert.equal(execSliceSamples(segs).length, 3)
    assert.equal(execSliceSamples(segs, 50, 500).length, 1)
    assert.deepEqual(execSliceSamples(segs, 50, 500), [150])
  })

  it('interArrivalSamples uses gaps between starts', () => {
    const segs = [
      makeSeg('Worker[1]', 'Core_0', 0, 50),
      makeSeg('Worker[1]', 'Core_0', 100, 140),
      makeSeg('Worker[1]', 'Core_0', 250, 280),
    ]
    assert.deepEqual(interArrivalSamples(segs), [100, 150])
    assert.deepEqual(interArrivalSamples(segs, 90, 260), [100, 150])
    assert.deepEqual(interArrivalSamples(segs, 120, 260), [150])
  })
})

describe('traceSummarySnapshot enrichment', () => {
  const traceA = makeTrace({
    timeMax: 1000,
    segments: [
      makeSeg('Worker[1]', 'Core_0', 0, 400),
      makeSeg('Worker[1]', 'Core_1', 0, 100),
      makeSeg('idle', 'Core_0', 400, 1000),
      makeSeg('idle', 'Core_1', 100, 1000),
    ],
    tickStiTimes: [0, 100, 200, 300, 400, 500, 600, 700, 800, 900],
  })
  const traceB = makeTrace({
    timeMax: 1000,
    segments: [
      makeSeg('Worker[1]', 'Core_0', 0, 200),
      makeSeg('Worker[1]', 'Core_1', 0, 200),
      makeSeg('idle', 'Core_0', 200, 1000),
      makeSeg('idle', 'Core_1', 200, 1000),
    ],
    tickStiTimes: [0, 100, 200, 500, 600, 700, 800, 900],
  })

  it('includes load balance and tick fields', () => {
    const snap = traceSummarySnapshot(traceA)
    assert.ok(snap.loadBalanceScore != null)
    assert.ok(snap.loadBalanceSigma != null)
    assert.equal(snap.tickMode, 'TICK')
    assert.equal(snap.tickCount, 10)
    assert.ok(typeof snap.tickHealth === 'string')
    assert.ok(snap.missedTicks >= 0)

    const coreRows = coreUtilPctRows(traceA)
    assert.equal(coreRows.length, 2)
    assert.ok(coreRows[0].pct > coreRows[1].pct)
  })

  it('summary compare rows include new metrics', () => {
    const rows = buildSummaryCompareRows(traceA, traceB)
    const labels = rows.map(r => r.label)
    assert.ok(labels.includes('Load Balance Score'))
    assert.ok(labels.includes('Load Balance σ'))
    assert.ok(labels.includes('Tick health'))
    assert.ok(labels.includes('Tick mode'))
    assert.ok(labels.includes('Tick count'))
    assert.ok(labels.includes('Missed ticks (est.)'))

    const tickCount = rows.find(r => r.label === 'Tick count')
    assert.equal(tickCount.a, 10)
    assert.equal(tickCount.b, 8)
  })
})

describe('new compare builders', () => {
  const traceA = makeTrace({
    timeMax: 1000,
    segments: [
      makeSeg('Worker[1]', 'Core_0', 0, 100),
      makeSeg('Worker[1]', 'Core_0', 200, 320),
      makeSeg('Worker[1]', 'Core_1', 400, 500),
      makeSeg('Helper[2]', 'Core_1', 0, 50),
      makeSeg('Helper[2]', 'Core_1', 150, 200),
    ],
  })
  const traceB = makeTrace({
    timeMax: 1000,
    segments: [
      makeSeg('Worker[1]', 'Core_0', 0, 80),
      makeSeg('Worker[1]', 'Core_0', 200, 280),
      makeSeg('Helper[2]', 'Core_1', 0, 40),
      makeSeg('Helper[2]', 'Core_1', 100, 140),
    ],
  })

  it('builds core util rows', () => {
    const rows = buildCoreUtilCompareRows(traceA, traceB)
    assert.ok(rows.length >= 1)
    assert.ok(rows.every(r => 'core' in r && 'utilA' in r && 'utilB' in r && 'delta' in r))
  })

  it('builds execution compare rows with Δ max and Shape Δ (KS)', () => {
    const rows = buildExecutionCompareRows(traceA, traceB)
    assert.ok(rows.length >= 1)
    const worker = rows.find(r => r.name.includes('Worker'))
    assert.ok(worker)
    assert.ok(worker.runsA >= 1)
    assert.ok(worker.maxA)
    assert.ok(worker.deltaMax != null)
    // shapeDelta is a 2dp KS string or '—'
    assert.ok(worker.shapeDelta === '—' || /^\d\.\d\d$/.test(worker.shapeDelta))
    // identical traces -> KS 0.00 wherever both sides have samples
    const same = buildExecutionCompareRows(traceA, traceA)
    assert.ok(same.every(r => r.shapeDelta === '0.00' || r.shapeDelta === '—'))
  })

  it('builds inter-arrival compare rows', () => {
    const rows = buildInterArrivalCompareRows(traceA, traceB)
    assert.ok(rows.length >= 1)
    const worker = rows.find(r => r.name.includes('Worker'))
    assert.ok(worker)
    assert.ok(worker.runsA >= 2)
    assert.ok(worker.avgA)
    assert.ok(worker.delta != null)
    // The number of intervals, as on the desktop, not of slices.
    const segs = traceA.segByMergeKey.get([...traceA.segByMergeKey.keys()].find(k => k.includes('Worker')))
    assert.equal(worker.runsA, interArrivalSamples(segs, null, null, traceA).length)
  })

  it('writes the changes of migrations as the desktop', () => {
    const moving = (dwell, n) => makeTrace({
      timeMax: 1000000,
      segments: Array.from({ length: n }, (_, i) => makeSeg('Runner[1]', `Core_${i % 2}`, i * 10000, i * 10000 + dwell)),
    })
    const [row] = buildMigrationCompareRows(moving(1000, 2), moving(1129, 6))
    const text = JSON.stringify(row)
    assert.match(text, /"\u2212\d+\.\d\d\/s"/)
    assert.match(text, /"\u2212129 [^"]*s"/)
  })

    it('CSV/HTML exports include new sections', () => {
    const summary = buildSummaryCompareRows(traceA, traceB)
    const coreUtil = buildCoreUtilCompareRows(traceA, traceB)
    const execution = buildExecutionCompareRows(traceA, traceB)
    const interArrival = buildInterArrivalCompareRows(traceA, traceB)
    const tables = {
      summary, coreUtil, execution, interArrival, sync: [],
      trends: [{ name: 'A.btf', tasks: 2, migrations: 1, loadBalance: 90, tickHealth: 'good', spanNs: 1000 }],
      shared_patterns: [{ task: 'Worker[1]', kind: 'block', count_a: 2, count_b: 1, reason: 'block for Worker[1]' }],
    }

    const csv = buildCompareCsv('A.btf', 'B.btf', false, tables)
    assert.match(csv, /Metric glossary,/)
    assert.match(csv, /Core Utilization/)
    assert.match(csv, /CPU A \(%\),CPU B \(%\),Δ \(pp\)/)
    assert.match(csv, /Util A \(%\),Util B \(%\),Δ \(pp\)/)
    assert.match(csv, /Execution Time/)
    assert.match(csv, /Inter-Arrival Time/)
    assert.match(csv, /Load Balance Score/)
    assert.match(csv, /Sync Objects/)
    assert.match(csv, /Response P99/)
    assert.match(csv, /Mutex Blocking/)
    assert.match(csv, /Shared Patterns/)
    assert.match(csv, /Trends/)

    const html = buildCompareHtml('A.btf', 'B.btf', false, tables)
    assert.match(html, /BTFViewer/)
    assert.match(html, /class="report-head"/)
    assert.match(html, /class="brand-icon"/)
    assert.match(html, /fill="#1C3A6E"/)
    assert.match(html, /class="report-toc"/)
    assert.match(html, /Table of Contents/)
    assert.match(html, /<details/)
    assert.match(html, /<h2>Overview<\/h2>/)
    assert.match(html, /Notable Changes/)
    assert.match(html, /Baseline A/)
    assert.match(html, /Candidate B/)
    assert.match(html, /Δ = Baseline A/)
    assert.match(html, /CPU A \(%\)/)
    assert.match(html, /Util A \(%\)/)
    assert.match(html, /Δ \(pp\)/)
    assert.match(html, /<h2>Core Utilization<\/h2>/)
    assert.match(html, /<h2>Execution Time<\/h2>/)
    assert.match(html, /<h2>Inter-Arrival Time<\/h2>/)
    assert.match(html, /<h2>Response P99<\/h2>/)
    assert.match(html, /<h2>Mutex Blocking<\/h2>/)
    assert.match(html, /<h2>Shared Patterns<\/h2>/)
    assert.match(html, /<h2>Trends<\/h2>/)
    assert.match(html, /<details class="report-card" id="sec-overview" open>/)
    assert.match(html, /compare-chart/)
    assert.match(html, /hydrateTraceCompareCharts/)
    assert.match(html, /Preemption count profile/)
    assert.match(html, /Synchronization activity profile/)
    assert.match(html, /Load-balance trend/)
    assert.match(html, /compare-chart-active/)
    assert.match(html, /compare-bar-in/)
    assert.match(html, /Core Utilization/)
    assert.match(html, /class="compare-visual"/)
    assert.match(html, /class="paired-fill a"/)
    assert.match(html, /class="paired-fill b"/)
    assert.match(html, /Core utilization</)
    assert.match(html, /Largest execution-time changes/)
    assert.match(html, /Largest inter-arrival changes/)
    assert.doesNotMatch(html, /Core Utilization Baseline A vs Candidate B/)
    assert.match(html, /var\(--series-a\)/)
    assert.match(html, /html\[data-theme="dark"\] \.paired-fill\.a/)
    assert.match(html, /repeating-linear-gradient/)
    assert.match(html, /html\[data-theme="dark"\] \.cmp-chart-bar\.minus/)
    assert.match(html, /--std-bar-h: 10px/)
    assert.match(html, /\.paired-row:hover \.paired-track/)
    assert.match(html, /\.migration-delta-unified \.delta-row:hover \.delta-track/)
    assert.match(html, /<div class="paired-row" title="[^"]+: A [^"]+ \u00b7 B /)
    assert.match(html, /--success: #34D399;/)
    assert.match(html, /--danger: #FB7185;/)
    assert.match(html, /\.cmp-chart-improved \{ fill: var\(--series-a-text\); \}/)
    assert.match(html, /\.cmp-chart-regressed \{ fill: var\(--series-b-text\); \}/)
    assert.match(html, /\.cmp-chart-bar\.minus \{ fill: var\(--series-a\); \}/)
    assert.match(html, /\.cmp-chart-bar\.plus \{ fill: var\(--series-b\); \}/)
    assert.doesNotMatch(html, /\.cmp-chart-bar\.improved/)
    assert.doesNotMatch(html, /\.cmp-chart-bar\.regressed/)
    assert.match(html, /class="compare-decision"/)
    assert.match(html, /class="compare-verdict-banner tone-/)
    assert.match(html, /class="compare-card compare-card-mover"/)
    assert.match(html, /<h2>Summary<\/h2>[\s\S]*class="compare-decision"/)
    assert.match(html, /Expand all/)
    assert.match(html, /Collapse all/)
    assert.match(html, /data-toc="expand"/)
    assert.match(html, /detail-note/)
    // Metric shorthand belongs to the owning table's note, not the top banner.
    const overview = html.split('<h2>Overview</h2>')[1].split('<h2>Trace Quality / Comparability</h2>')[0]
    assert.doesNotMatch(overview, /STI = software trace item/)
    assert.match(html, /σ = util stddev\./)
    assert.match(html, /Ping = A↔B core ping-pong; \/tick/)
    assert.match(html, /STI = software trace item\./)
    assert.match(html, /P99 = 99th percentile\./)
    assert.match(html, /Search table/)
    assert.match(html, /Show all/)
    assert.doesNotMatch(html, /data-csv/)
    assert.match(html, /toc-count/)
    assert.match(html, /report-toc-lead/)
    assert.match(html, /CPU &amp; Cores/)
  })

  it('exports summary change bars and migration heatmap in HTML', () => {
    const summary = [
      { label: 'Migrations (total)', a: '10', b: '25', delta: '−15' },
      { label: 'Blocking total', a: '1 ms', b: '3 ms', delta: '−2 ms' },
      { label: 'Tasks', a: '5', b: '5', delta: '0' },
    ]
    const migrations = [
      {
        name: 'QP[1]', migrationsA: 2, migrationsB: 12, delta: -10,
        rateA: '1/s', rateB: '2/s', rateDelta: '−1/s',
        dwellA: '1 ms', dwellB: '2 ms', dwellDelta: '−1 ms',
        pingA: 0, pingB: 1, coresA: 2, coresB: 2, primaryA: '0 90%', primaryB: '1 80%',
      },
      {
        name: 'CS[2]', migrationsA: 8, migrationsB: 1, delta: 7,
        rateA: '2/s', rateB: '0.2/s', rateDelta: '+1.8/s',
        dwellA: '2 ms', dwellB: '1 ms', dwellDelta: '+1 ms',
        pingA: 2, pingB: 0, coresA: 3, coresB: 1, primaryA: '1 70%', primaryB: '0 90%',
      },
    ]
    const html = buildCompareHtml('A.btf', 'B.btf', false, { summary, migrations })
    assert.match(html, /Summary changes/)
    assert.match(html, /class="compare-decision"/)
    assert.match(html, /class="compare-verdict-banner tone-/)
    assert.match(html, /Migration Δ heatmap/)
    assert.match(html, /QP\[1\]/)
  })

  it('formats CPU/util deltas with pp and unicode minus', () => {
    const top = buildTopTasksCompareRows(traceA, traceB)
    assert.ok(top.some(r => /\bpp\b/.test(String(r.delta))))
    const util = buildCoreUtilCompareRows(traceA, traceB)
    assert.ok(util.some(r => /\bpp\b/.test(String(r.delta))))
    const neg = [...top, ...util].find(r => String(r.delta).includes('−'))
    if (neg) assert.doesNotMatch(String(neg.delta), /^-/)
  })

  it('unlimited export includes every task', () => {
    const segsA = []
    const segsB = []
    for (let i = 0; i < 16; i++) {
      segsA.push(makeSeg(`W[${i}]`, 'Core_0', 0, 50 + i))
      segsB.push(makeSeg(`W[${i}]`, 'Core_0', 0, 40 + i))
    }
    const manyA = makeTrace({ timeMax: 200, segments: segsA })
    const manyB = makeTrace({ timeMax: 200, segments: segsB })
    const capped = buildAllCompareTables(manyA, manyB)
    const full = buildAllCompareTables(manyA, manyB, null, null, false, null, 0)
    assert.equal(capped.top.length, 10)
    assert.equal(full.top.length, 16)
    assert.equal(capped.execution.length, 15)
    assert.equal(full.execution.length, 16)
    const html = buildCompareHtml('A', 'B', false, full)
    assert.match(html, /W\[15\]/)
    assert.match(html, /W\[10\]/)
  })

  it('deadline misses use Settings taskDeadlines', () => {
    const longA = makeTrace({
      timeMax: 400,
      timeScale: 'ns',
      segments: [
        makeSeg('Worker[1]', 'Core_0', 0, 100),
        makeSeg('Worker[1]', 'Core_0', 200, 400),
      ],
    })
    const shortB = makeTrace({
      timeMax: 120,
      timeScale: 'ns',
      segments: [
        makeSeg('Worker[1]', 'Core_0', 0, 50),
        makeSeg('Worker[1]', 'Core_0', 80, 120),
      ],
    })
    const none = buildSummaryCompareRows(longA, shortB)
    const dlNone = none.find(r => r.label === 'Deadline misses')
    assert.equal(dlNone.a, 0)
    assert.equal(dlNone.b, 0)

    const rows = buildSummaryCompareRows(
      longA, shortB, null, null, false, { 'Worker[1]': 150 })
    const dl = rows.find(r => r.label === 'Deadline misses')
    assert.ok(dl.a > 0)
    assert.equal(dl.b, 0)

    // A plain name stands for every task of that name.
    for (const deadlines of [{ Worker: 150 }, { Worker: 1, 'Worker[1]': 150 }]) {
      assert.deepEqual(buildSummaryCompareRows(longA, shortB, null, null, false, deadlines), rows)
    }

    // Deadlines are set in ns: 150 µs is met by the ns trace, missed in µs.
    const misses = (scale) => {
      longA.timeScale = scale
      return buildSummaryCompareRows(longA, longA, null, null, false, { 'Worker[1]': 150_000 })
        .find(r => r.label === 'Deadline misses')
    }
    assert.deepEqual([misses('us').a, misses('us').b], [dl.a, dl.a])
    assert.deepEqual([misses('ns').a, misses('ns').b], [0, 0])
  })

  it('top tasks lookup uses the full dataset', () => {
    const traceA = makeTrace({
      timeMax: 1000,
      timeScale: 'ns',
      segments: [
        makeSeg('W[0]', 'Core_0', 0, 1000),
        makeSeg('W[1]', 'Core_0', 0, 900),
        makeSeg('W[2]', 'Core_0', 0, 800),
        makeSeg('W[3]', 'Core_0', 0, 50),
      ],
    })
    const traceB = makeTrace({
      timeMax: 1000,
      timeScale: 'ns',
      segments: [
        makeSeg('W[0]', 'Core_0', 0, 40),
        makeSeg('W[1]', 'Core_0', 0, 30),
        makeSeg('W[2]', 'Core_0', 0, 20),
        makeSeg('W[3]', 'Core_0', 0, 900),
      ],
    })
    const rows = buildTopTasksCompareRows(traceA, traceB, null, null, false, 3)
    const byName = Object.fromEntries(rows.map(r => [r.name, r]))
    assert.ok(byName['W[2]'])
    assert.ok(byName['W[3]'])
    assert.notEqual(byName['W[2]'].cpuB, '—')
    assert.notEqual(byName['W[3]'].cpuA, '—')
    const summary = buildSummaryCompareRows(traceA, traceB)
    const p99 = summary.find(r => r.label === 'Response P99 (worst task)')
    assert.match(String(p99.a), /\(/)
    assert.match(String(p99.b), /\(/)
  })
})

it('exports context in Overview and one decision block in Summary', () => {
  const a = makeTrace({ segments: [makeSeg('Worker', 'Core_0', 0, 100)] })
  const b = makeTrace({ segments: [makeSeg('Worker', 'Core_0', 0, 200)] })
  const html = buildCompareHtml('Baseline', 'Candidate', false, buildAllCompareTables(a, b))
  const overview = html.split('<h2>Overview</h2>')[1].split('<h2>Trace Quality / Comparability</h2>')[0]
  const summary = html.split('<h2>Summary</h2>')[1].split('<h2>Overview</h2>')[0]
  assert.match(overview, /Comparison identity/)
  assert.doesNotMatch(overview, /compare-verdict-banner|compare-card-k|Notable Changes/)
  assert.match(summary, /Notable Changes/)
  assert.match(summary, /All summary metrics/)
  assert.doesNotMatch(summary, /compare-decision-identity|compare-comparability-warn/)
  assert.equal((html.match(/class="compare-verdict-banner tone-/g) || []).length, 1)
  assert.ok((html.match(/class="compare-next"/g) || []).length <= 1)
  assert.ok(html.indexOf('<h2>Summary</h2>') < html.indexOf('<h2>Largest Relative Changes</h2>'))
  assert.ok(html.indexOf('<h2>Summary</h2>') < html.indexOf('<h2>Overview</h2>'))
  assert.ok(summary.indexOf('class="compare-cards"') < summary.indexOf('class="compare-verdict-banner'))

})

it('rounds sample averages with the desktop half-even convention', () => {
  assert.equal(summarizeTimeSamples([2192, 2193], 'ns').avgNs, 2192)
  assert.equal(summarizeTimeSamples([2193, 2194], 'ns').avgNs, 2194)
})

describe('buildPreemptionCompareRows', () => {
  /** Tasks on a core of their own, each preempted `times` by others. */
  function preempted(victims) {
    const segments = []
    victims.forEach(([task, times, other = () => `By_${task}[9]`], i) => {
      const core = `Core_${i}`
      for (let n = 0; n <= times; n++) {
        segments.push(makeSeg(task, core, n * 20, n * 20 + 10))
        if (n < times) segments.push(makeSeg(other(n), core, n * 20 + 10, n * 20 + 20))
      }
    })
    return makeTrace({ timeMax: 100_000, segments })
  }

  it('ranks by the higher count of the two traces', () => {
    const a = preempted([['Both[1]', 5], ['OnlyA[2]', 8], ['Few[3]', 3]])
    const b = preempted([['Both[1]', 6], ['OnlyB[4]', 12], ['Few[3]', 4]])
    const rows = buildPreemptionCompareRows(a, b).filter(r => !r.name.startsWith('By_'))
    assert.deepEqual(rows.map(r => [r.name, r.countA, r.countB]), [
      ['OnlyB[4]', 0, 12], ['OnlyA[2]', 8, 0], ['Both[1]', 5, 6], ['Few[3]', 3, 4],
    ])
    assert.equal(buildPreemptionCompareRows(a, b, null, null, false, 1)[0].name, 'OnlyB[4]')
  })

  it('counts every preemption, however many tasks took part', () => {
    const a = preempted([['Main[1]', 2100, n => `P${n}[${n + 10}]`]])
    const [row] = buildPreemptionCompareRows(a, a)
    assert.deepEqual([row.name, row.countA, row.totalA], ['Main[1]', 2100, '21.000 ms'])
  })
})

describe('buildSyncCompareRows', () => {
  it('has the rows of the desktop, lock-bounce migrations included', () => {
    const core = n => `Core_${n % 2}`
    const bouncing = makeTrace({
      hasSyncObjectInstrumentation: true,
      segments: [0, 1, 2, 3].map(n => makeSeg('Mover[1]', core(n), n * 100, n * 100 + 50)),
    })
    const hold = { holderMk: 'Mover[1]', takeCore: 'Core_0', giveCore: 'Core_1', startNs: 0, stopNs: 210, durationNs: 210 }
    bouncing.syncObjects = new Map([['mutex:M', { kind: 'mutex', key: 'mutex:M', ptr: 'M', holds: [hold], issues: [] }]])
    const plain = makeTrace({ segments: [makeSeg('Mover[1]', 'Core_0', 0, 50)] })
    const rows = buildSyncCompareRows(bouncing, plain)
    assert.deepEqual(rows.map(r => r.label), [
      'Sync objects', 'Holds (paired)', 'Issues', 'Lock-bounce migrations',
      'Core Affinity Violations (bounce)', 'Mutex objects', 'Semaphore objects', 'Queue objects',
    ])
    // It moved at 100, 200 and 300, and held the mutex until 210.
    assert.deepEqual([rows[3].a, rows[3].b, rows[3].delta], [2, 0, '+2'])
    const tab = { cursors: [150, null, 400, null], scopeToCursors: true }
    assert.equal(buildSyncCompareRows(bouncing, plain, tab, null, true)[3].a, 1)
  })
})

describe('ksStatistic', () => {
  it('compares the curves after all samples of the same value', () => {
    assert.equal(ksStatistic(Array(100).fill(5), Array(10).fill(5)), 0)
    // A: half of the samples are 1; B: three of four.
    assert.equal(ksStatistic([1, 1, 2, 2], [1, 1, 1, 2]), 0.25)
    assert.equal(ksStatistic([1, 2], [3, 4, 5]), 1)
  })
})

describe('Migrated tasks', () => {
  it('counts only the tasks that changed core in the range', () => {
    const t = makeTrace({
      segments: [
        makeSeg('Early[1]', 'Core_0', 0, 100), makeSeg('Early[1]', 'Core_1', 200, 300),
        makeSeg('Early[1]', 'Core_1', 5000, 5100),
        makeSeg('Late[2]', 'Core_0', 5000, 5100), makeSeg('Late[2]', 'Core_1', 5200, 5300),
      ],
    })
    assert.equal(traceSummarySnapshot(t).migratedTasks, 2)
    assert.equal(traceSummarySnapshot(t, 5000, 6000).migratedTasks, 1)
    assert.equal(traceSummarySnapshot(t, 0, 10000).migratedTasks, 2)
  })
})

describe('Mutex blocking in Trace Compare', () => {
  // Every task waits 100 at each of two mutexes.
  const waiting = (tasks) => {
    const t = makeTrace({ timeScale: 'ns' })
    const objects = new Map()
    for (let n = 0; n < tasks; n++) {
      for (const m of ['a', 'b']) {
        const key = `mutex:${n}${m}`
        const hold = (name, startNs, stopNs) => ({ holderMk: name, holderLabel: name, startNs, stopNs })
        objects.set(key, { kind: 'mutex', key, holds: [hold('O[99]', 1000, 1100), hold(`T${n}[${n}]`, 1100, 1110)] })
      }
    }
    t.syncObjects = objects
    return t
  }

  it('counts every wait, not only the pairs that the table shows', () => {
    const out = compareAnalysisTables(waiting(40), waiting(1), null, null, null, null, null, null)
    assert.equal(out.metrics.mutex_ns_a, 40 * 200)
    assert.equal(out.metrics.mutex_ns_b, 200)
    assert.equal(out.mutex_block.length, 40)
    assert.deepEqual(out.mutex_block.find(r => r.name === 'T0[0]'),
      { name: 'T0[0]', total_a: 200, total_b: 200, delta_ns: 0 })
  })
})

describe('Trace Compare of many tasks', () => {
  // Each of 20 tasks runs 1 ms in A and 3 ms in B.
  const [a, b] = [1_000_000, 3_000_000].map(step => makeTrace({
    timeScale: 'ns', timeMax: 20 * step,
    segments: Array.from({ length: 20 }, (_, i) => makeSeg(`W[${i}]`, 'Core_0', i * step, (i + 1) * step)),
  }))
  const tables = buildAllCompareTables(a, b, null, null, false, null, 0)

  it('counts all changes in the text for the assistant', () => {
    const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
    const code = /^function buildAiCompareContext\([\s\S]*?^}$/m.exec(app)[0]
    const scope = {
      tabs: { value: [a, b].map((trace, id) => ({ id, name: `T${id}`, trace, cursors: [] })) },
      appSettings: {}, lastAiCompare: null, compareAiTabs: () => null, traceTaskNames: () => [],
      buildAllCompareTables, buildCompareCsv,
    }
    const build = new Function(...Object.keys(scope), `${code}\nreturn buildAiCompareContext`)(...Object.values(scope))
    const text = build(0, 1).findingsText
    const { cards } = compareNotableChanges(tables)
    assert.ok(cards.regressions >= 20)
    assert.ok(text.includes(`Status cards,regressions ${cards.regressions},`))
    // The tables stay short, and say so. Exports list all.
    const rows = csv => csv.split('\nExecution Time\n')[1].split('\n\n')[0].split('\n').slice(1)
    assert.equal(rows(text).length, 15 + 1)
    assert.equal(rows(text).at(-1), '… 5 more row(s) not listed')
    assert.equal(rows(buildCompareCsv('A', 'B', false, tables)).length, 20)
    assert.doesNotMatch(buildCompareCsv('A', 'B', false, tables), /not listed/)
  })

  it('has bars of times with a unit in the report', () => {
    const html = buildCompareHtml('A', 'B', false, tables)
    const bars = title => html.split(title)[1].split('<table')[0]
    const values = text => new Set([...text.matchAll(/paired-value">([^<]*)</g)].map(m => m[1]))
    const times = bars('Largest execution-time changes')
    assert.match(times, /title="W\[\d+\]: A 1 ms · B 3 ms"/)
    assert.deepEqual(values(times), new Set(['1 ms', '3 ms']))
    assert.deepEqual(values(bars('Top CPU consumers')), new Set(['5.0']))
  })
})

describe('cursorRangeForCursors', () => {
  it('leaves empty cursor slots out', () => {
    const none = { lo: null, hi: null }
    assert.deepEqual(cursorRangeForCursors([null, null, null, null]), none)
    assert.deepEqual(cursorRangeForCursors([500, null, null, null]), none)
    assert.deepEqual(cursorRangeForCursors([null, 900, null, 500]), { lo: 500, hi: 900 })
  })
})
