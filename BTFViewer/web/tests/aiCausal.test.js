import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it, beforeEach } from 'node:test'
import { gunzipSync } from 'node:zlib'
import { parseBtf } from '../src/parser/btfParser.js'
import { summarizeNumericSamples } from '../src/utils/histogramModel.js'
import {
  analyzeDistribution,
  analyzePeriodicity,
  collectPeriodicityTimes,
  analyzeTemporalCausality,
  buildTaskDependencyGraph,
  collectDependencyEdges,
  challengeConclusion,
  closeInvestigation,
  clusterIncidents,
  decomposeResponseTime,
  investigationMemory,
  rankRootCauses,
  setInvestigationMemory,
  summarizeInvestigationContext,
  verifyClaim,
} from '../src/utils/aiCausal.js'
import {
  analyzePeriodicityTool, dependencyTraceContext, periodicityTraceContext,
} from '../src/utils/aiTools.js'

describe('periodicity of a task', () => {
  const seg = start => ({ start, end: start + 1 })
  const trace = {
    tasks: ['CS[22]'],
    tickStiTimes: [0, 1000, 2000, 3000],
    taskRepr: new Map([['CS[22]', 'CS[22]']]),
    segByMergeKey: new Map([['CS[22]', [0, 300, 600, 900].map(seg)]]),
  }
  const run = (task, opts = {}) => {
    const { ok, message, data } = analyzePeriodicityTool(
      [], { ...periodicityTraceContext(trace, task), ...opts })
    return { ok, message, ...data }
  }

  it('is not that of the tick', () => {
    const facts = out => [out.p50, out.source, out.task]
    assert.deepEqual(facts(run('CS[22]')), [300, 'release', 'CS[22]'])
    assert.deepEqual(facts(run('CS[22]', { source: 'tick' })), [1000, 'tick', ''])
    assert.deepEqual(facts(run('')), [1000, 'tick', ''])
    // Too few releases in the window, or an unknown task: no answer, not the tick's.
    assert.equal(run('CS[22]', { lo: 500, hi: 5000 }).ok, false)
    const out = run('Nope[9]')
    assert.equal(out.ok, false)
    assert.match(out.message, /Nope\[9\]/)
  })
})

const findings = [
  {
    id: 'blk',
    title: 'Mutex blocking',
    text: 'CS[22] blocked waiting for Mutex held by Idle[1] jump:1000',
    task: 'CS[22]',
    time: 1000,
  },
  {
    id: 'pre',
    title: 'Preemption',
    text: 'High[3] preempts CS[22] jump:2000',
    task: 'High[3]',
    time: 2000,
  },
]

describe('aiCausal engines', () => {
  beforeEach(() => setInvestigationMemory([]))

  it('leaves the times of other tasks out of the response time of a task', () => {
    const list = [
      { title: 'Largest execution-time maxima',
        text: 'Longest observed slices: Runner[1] (Max 839.000 µs), Low[63] (Max 125.000 µs).' },
      { title: 'Off-CPU gaps',
        text: 'blocked: Med[64] (n=228, Max 9.000 ms), Low[63] (n=117, Max 6.969 ms)' },
      { title: 'Excessive core migration',
        text: 'High: Med[64] (Migr=30, Dwell=99.000 ms); Low[63] (Migr=22, Dwell=—)' },
      { title: 'Mutex wait', text: 'Low[63] waits 2 ms for Med[64]' },
    ]
    const split = opts => Object.fromEntries(
      decomposeResponseTime(list, opts).parts.map(p => [p.bucket, p.ms]))
    for (const task of ['Low[63]', 'low']) {
      assert.deepEqual(split({ task }), { mutex_blocking: 8.969, execution: 0.125 })
    }
    // Without a task the longest of all counts.
    assert.deepEqual(split(), { mutex_blocking: 11, execution: 0.839, migration: 99 })
  })

  it('knows the own times of a task with a space in its name', () => {
    const list = [
      { title: 'Off-CPU gaps', text: 'blocked: Med[64] (n=9, Max 9.000 ms), Tmr Svc[3] (n=5, Max 2.000 ms)' },
      { title: 'Largest execution-time maxima',
        text: 'Longest observed slices: Tmr Svc[3] (Max 500.000 µs), Net Svc[4] (Max 800.000 µs).' },
    ]
    for (const task of ['Tmr Svc[3]', 'Tmr Svc', 'tmr svc']) {
      assert.deepEqual(decomposeResponseTime(list, { task }).parts.map(p => [p.bucket, p.ms]),
        [['mutex_blocking', 2], ['execution', 0.5]], task)
    }
  })

  it('orders a temporal chain and dependency graph', () => {
    const chain = analyzeTemporalCausality(findings, { task: 'CS[22]' })
    assert.equal(chain.ok, true)
    assert.ok(chain.events.length >= 1)
    const graph = buildTaskDependencyGraph(findings)
    assert.ok(graph.nodes.length > 0)
    assert.equal(graph.source, 'findings')
    const parts = decomposeResponseTime(findings, { task: 'CS[22]' })
    assert.ok(parts.parts.length > 0)
    assert.ok(rankRootCauses(findings).ranked.length > 0)
  })

  it('builds a BTF wait/preempt/migrate graph', () => {
    const syncHolds = [
      {
        kind: 'mutex', key: 'mutex:M', holder: 'Holder[1]',
        start_ns: 0, stop_ns: 100, duration_ns: 100,
      },
      {
        kind: 'mutex', key: 'mutex:M', holder: 'Waiter[2]',
        start_ns: 100, stop_ns: 150, duration_ns: 50,
      },
    ]
    const preemptions = [
      { preemptor: 'Hog[3]', victim: 'Waiter[2]', count: 2, weight: 80 },
    ]
    const migrations = [
      { task: 'Waiter[2]', from_core: 'Core_0', to_core: 'Core_1' },
    ]
    const priorityEpisodes = [
      { task: 'Holder[1]', inherited: true, start: 50, medium_tasks: ['Hog[3]'] },
    ]
    const kinds = new Set(collectDependencyEdges({
      syncHolds, preemptions, migrations, priorityEpisodes,
    }).map(e => `${e.from}|${e.to}|${e.kind}`))
    assert.ok(kinds.has('Holder[1]|mutex:M|owns'))
    assert.ok(kinds.has('Waiter[2]|mutex:M|waits-for'))
    assert.ok(kinds.has('Holder[1]|Waiter[2]|blocks'))
    assert.ok(kinds.has('Hog[3]|Waiter[2]|preempts'))
    assert.ok(kinds.has('Waiter[2]|Core_1|migrates-to'))
    assert.ok(kinds.has('Holder[1]|Waiter[2]|inherits-priority-from'))
    assert.ok(!kinds.has('Holder[1]|Hog[3]|inherits-priority-from'))
    const graph = buildTaskDependencyGraph([], {
      syncHolds, preemptions, migrations, priorityEpisodes, task: 'Waiter[2]',
    })
    assert.equal(graph.source, 'btf')
    assert.ok(graph.responsible.includes('Holder[1]'))
    assert.ok(graph.responsible.includes('Hog[3]'))
    assert.ok(graph.disclaimer.includes('BTF'))
  })

  it('counts the preemptions of a preempts edge', () => {
    const edges = collectDependencyEdges({
      preemptions: [{ preemptor: 'Hog[3]', victim: 'Low[2]', count: 200, weight: 80 }],
    })
    assert.deepEqual(edges.map(e => [e.count, e.weight]), [[200, 80]])
  })

  it('inherits a priority from the waiter, only if it is known', () => {
    const donors = (syncHolds, episode) => collectDependencyEdges({
      syncHolds,
      priorityEpisodes: [{ task: 'Low[1]', inherited: true, medium_tasks: ['Med[2]'], ...episode }],
    }).filter(e => e.kind === 'inherits-priority-from').map(e => e.to)
    const hold = (key, holder, start, stop) => ({
      kind: 'mutex', key, holder, start_ns: start, duration_ns: stop - start,
    })
    const one = [hold('mutex:A', 'Low[1]', 0, 100), hold('mutex:A', 'High[3]', 100, 120)]
    const two = [...one, hold('mutex:B', 'Low[1]', 10, 90), hold('mutex:B', 'Med[2]', 95, 99)]
    assert.deepEqual(donors(one, { start: 50 }), ['High[3]'])
    assert.deepEqual(donors(one, { start: 200 }), ['priority'])
    assert.deepEqual(donors(one, {}), ['priority'])
    assert.deepEqual(donors(two, { start: 50 }), ['priority'])
    // A boost by vTaskPrioritySet() is not inheritance.
    assert.deepEqual(donors(one, { start: 50, inherited: false, inversion_suspect: true }), [])
  })

  it('finds the waiting tasks of the example trace', async () => {
    const file = new URL('../../../tracedata/example.btf.gz', import.meta.url)
    const trace = await parseBtf(gunzipSync(readFileSync(file)).toString())
    const edges = collectDependencyEdges(dependencyTraceContext(trace))
    assert.deepEqual(
      edges.filter(e => e.kind === 'inherits-priority-from').map(e => [e.from, e.to, e.count]),
      [['Low[63]', 'High[65]', 3], ['Med[64]', 'Low[63]', 3]])
    const pair = edges.find(e => e.kind === 'preempts' && e.from === 'Med[64]' && e.to === 'Low[63]')
    assert.equal(pair.count, 228)
  })

  it('takes shares from times, not from task ids', () => {
    for (const id of [3, 9000]) {
      const list = [
        { title: 'Highest CPU consumers', text: `Largest share of active CPU time: Med[${id}] (20.0%).` },
        { title: 'Largest execution-time maxima', text: `Longest observed slices: Med[${id}] (Max 500.000 µs).` },
        {
          title: 'Off-CPU gaps',
          text: `blocked: Med[${id}] (n=228, Max 0.500 ms), Low[1] (n=9, Max 1.500 ms)`,
        },
        { title: 'Excessive core migration', text: `Med[${id}] (Migr=595)`, value: null },
      ]
      const split = decomposeResponseTime(list)
      assert.deepEqual(split.parts.map(p => [p.bucket, p.ms, p.pct]),
        [['mutex_blocking', 1.5, 75], ['execution', 0.5, 25]])
      assert.equal(split.findings_used, 2)
      const { ranked } = rankRootCauses(list)
      assert.deepEqual(ranked.map(r => [r.id, r.score]),
        [['mutex_blocking', 0.75], ['execution', 0.25], ['migration', 0]])
      assert.ok('note' in ranked[2])
      assert.ok(!('note' in ranked[0]))
      const dist = analyzeDistribution([], { findings: list })
      assert.deepEqual([dist.n, dist.min, dist.max], [2, 0.5, 1.5])
      const guess = rankRootCauses([], { hypotheses: [{ hypothesis: `Med[${id}] starves` }] })
      assert.equal(guess.ranked[0].score, 0.55)
    }
    // Without any time, each finding counts the same.
    assert.deepEqual(rankRootCauses(findings).ranked.map(r => r.score), [0.5, 0.5])
  })

  it('leaves a claim open that cannot be looked up', () => {
    for (const claim of ['中斷導致延遲', 'CS[22] 被互斥鎖阻塞', 'CS[22] wird zu oft verschoben']) {
      for (const extra of [{}, { evidence: ['jump:100'] }, { subject: 'CS[22]' }]) {
        assert.equal(verifyClaim(claim, { findings, ...extra }).verdict, 'inconclusive', claim)
      }
    }
    const checks = claim => Object.fromEntries(
      verifyClaim(claim, { findings }).checks.map(c => [c.check, c.ok]))
    assert.deepEqual(checks('CS[22] 被互斥鎖阻塞'), { evidence_lookup: false, tasks: true })
    assert.deepEqual(checks('XY[99] 被互斥鎖阻塞'), { evidence_lookup: false, tasks: false })
    assert.equal(verifyClaim('CS[22] blocked on mutex', { findings }).verdict, 'confirmed')
    assert.equal(verifyClaim('mutex contention', {
      findings: [{ title: 'Excessive core migration' }],
    }).verdict, 'rejected')
  })

  it('counts a jump time once as evidence', () => {
    const out = verifyClaim('mutex', { evidence: ['jump:100', '200', 300, ''], findings })
    assert.deepEqual(out.evidence_times, [100, 200, 300])
  })

  it('has the percentiles and the sigma of the Statistics tables', () => {
    for (const n of [1, 2, 4, 12, 20, 21, 1000]) {
      const values = Array.from({ length: n }, (_, i) => (i + 1) ** 2)
      const table = summarizeNumericSamples(values)
      const dist = analyzeDistribution(values)
      for (const key of ['p50', 'p95', 'p99', 'stddev']) {
        assert.ok(Math.abs(dist[key] - table[key]) < 1e-5, `${n} ${key}`)
      }
    }
    assert.equal(analyzeDistribution(Array.from({ length: 1000 }, (_, i) => i + 1))['p99.9'], 999)
    assert.equal(analyzePeriodicity([0, 10, 30, 60, 100]).p50, 20)
  })

  it('knows every preemption of the task asked about, however rare', () => {
    // Main is preempted by 2,100 tasks for 10 each, Rare by one for 1.
    const main = [], other = [], tasks = []
    for (let n = 0; n <= 2100; n++) main.push({ task: 'Main[1]', core: 'Core_0', start: n * 20, end: n * 20 + 10 })
    for (let n = 0; n < 2100; n++) other.push({ task: `P${n}[${n + 10}]`, core: 'Core_0', start: n * 20 + 10, end: n * 20 + 20 })
    const rare = [
      { task: 'Rare[2]', core: 'Core_1', start: 0, end: 5 },
      { task: 'Hog[3]', core: 'Core_1', start: 5, end: 6 },
      { task: 'Rare[2]', core: 'Core_1', start: 6, end: 9 },
    ]
    const trace = { segByMergeKey: new Map(), coreSegs: new Map(), taskRepr: new Map(), migrations: [], timeScale: 'ns' }
    for (const seg of [...main, ...other, ...rare]) {
      if (!trace.taskRepr.has(seg.task)) tasks.push(seg.task)
      trace.taskRepr.set(seg.task, seg.task)
      for (const [map, key] of [[trace.segByMergeKey, seg.task], [trace.coreSegs, seg.core]]) {
        if (!map.has(key)) map.set(key, [])
        map.get(key).push(seg)
      }
    }
    for (const segs of trace.coreSegs.values()) segs.sort((a, b) => a.start - b.start)
    const { preemptions } = dependencyTraceContext({ ...trace, tasks })
    assert.equal(preemptions.length, 2101)
    assert.deepEqual(preemptions.at(-1), { preemptor: 'Hog[3]', victim: 'Rare[2]', count: 1, weight: 1 })
    const graph = buildTaskDependencyGraph([], { preemptions, task: 'Rare[2]' })
    assert.deepEqual(graph.edges.map(e => [e.from, e.kind, e.to]), [['Hog[3]', 'preempts', 'Rare[2]']])
  })

  it('keeps the edges of the task asked about, however light', () => {
    // Twenty tasks preempt Mid for much longer than Mid does Quiet.
    const preemptions = Array.from({ length: 20 }, (_, n) => ({ preemptor: `B${n}[${n}]`, victim: 'Mid[50]', weight: 1000 + n }))
    preemptions.push({ preemptor: 'Mid[50]', victim: 'Quiet[60]', weight: 1 })
    const graph = task => buildTaskDependencyGraph([], { preemptions, task, maxEdges: 10 }).edges.map(e => [e.from, e.to])
    assert.deepEqual(graph('Quiet[60]').slice(0, 2), [['Mid[50]', 'Quiet[60]'], ['B19[19]', 'Mid[50]']])
    assert.equal(graph('Quiet[60]').length, 10)
    assert.ok(!graph('').flat().includes('Quiet[60]'))
  })

  it('orders ties like the desktop', () => {
    const preemptions = ['b[1]', 'B_2[2]', 'B[3]', 'a[4]'].map(preemptor => ({ preemptor, victim: 'V[9]', weight: 5 }))
    assert.deepEqual(collectDependencyEdges({ preemptions }).map(e => e.from), ['B[3]', 'B_2[2]', 'a[4]', 'b[1]'])
  })

  it('never takes the range of an AI tool from empty cursor slots', () => {
    const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
    const start = app.indexOf('function dispatchAiTool(')
    const tools = app.slice(start, app.indexOf('\n}\n', start))
    assert.equal(tools.match(/= cursorRangeForCursors\(cursors\.value\)/g).length, 6)
    assert.doesNotMatch(tools, /Math\.min\(\.\.\./)
  })

  it('verifies claims and challenges conclusions', () => {
    const hit = verifyClaim('CS[22] blocked on mutex', {
      subject: 'CS[22]',
      findings,
    })
    assert.ok(['confirmed', 'rejected', 'inconclusive'].includes(hit.verdict))
    assert.equal(challengeConclusion('mutex blocking', { findings }).ok, true)
  })

  it('stores memory and closes the case', () => {
    const stored = investigationMemory('store', {
      record: { finding: 'Mutex blocking', pattern: 'mutex', fix: 'pin' },
      findings,
    })
    assert.equal(stored.count, 1)
    assert.ok(investigationMemory('recall', { findings }).matches.length > 0)
    assert.equal(closeInvestigation('mutex', { findings }).case.status, 'closed')
  })

  it('computes distribution, periodicity, clusters, and summary', () => {
    const dist = analyzeDistribution([1, 2, 3, 10], { metric: 'ms' })
    assert.equal(dist.n, 4)
    assert.equal(dist.source, 'values')
    assert.equal(dist.p50, 2)
    assert.equal(dist.p90, 10)
    assert.equal(dist['p99.9'], 10)
    assert.ok(dist.stddev > 0)
    assert.ok(dist.cv > 0)
    assert.equal(dist.outlier_rate, 0)
    assert.ok(analyzeDistribution([...Array(50).fill(1), 100]).outlier_rate > 0)
    const found = analyzeDistribution([], { findings: [{ text: 'blocked 12 ms jump:1000' }] })
    assert.equal(found.source, 'findings')
    assert.ok(found.n >= 1)
    assert.equal(analyzePeriodicity([10, 20, 30, 40]).ok, true)
    const stable = analyzePeriodicity([10, 20, 30, 40])
    assert.equal(stable.kind, 'stable period')
    assert.equal(analyzePeriodicity([0, 12, 24, 36], { expected: 10 }).kind, 'period drift')
    assert.equal(analyzePeriodicity([0, 10, 19, 32, 41], { expected: 10 }).kind, 'release jitter')
    assert.equal(analyzePeriodicity([0, 10, 20, 50], {
      expected: 10,
      findings: [{ title: 'preempt', text: 'ISR preempts CS[22]' }],
    }).kind, 'scheduler interference')
    assert.equal(analyzePeriodicity([0, 10, 20, 30], {
      expected: 10,
      durations: [1, 8, 2, 9],
    }).kind, 'execution-time variation')
    assert.deepEqual(
      collectPeriodicityTimes([], { source: 'tick', tickTimes: [0, 1000, 2000, 3000] }),
      [0, 1000, 2000, 3000],
    )
    assert.ok(clusterIncidents(findings, { windowNs: 500 }).incidents.length > 0)
    const summary = summarizeInvestigationContext(findings, {
      toolsRun: ['investigate'],
      conclusion: 'mutex',
    })
    assert.equal(summary.summary.finding_count, 2)
  })
})
