/** Numbers, names and times in the results of the AI tools.
 * Same cases as BTFViewer/tests/test_ai_tool_accuracy.py. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { ref } from 'vue'

import { buildTaskDependencyGraph } from '../src/utils/aiCausal.js'
import {
  appendWcetAnomalyFinding,
  buildCorrelationTimeline,
  buildCriticalPath,
  comparePerformanceMetrics,
  conclusionStatusFromPayload,
  defaultInvestigationPlan,
  detectAnomalies,
  extractEvidencePanelPayload,
  formatEvidencePanelMarkdown,
  markPlanStepsFromTools,
  mergeEvidencePanelPayload,
  parseWhatIfChange,
  runOptimizationExperiments,
  scoreAgainstBaseline,
  simulateWhatIf,
  updateBaselineProfile,
} from '../src/utils/aiInvestigation.js'
import { markdownToSafeHtml } from '../src/utils/aiMarkdown.js'
import { planInvestigation } from '../src/utils/aiPlanner.js'
import * as aiTools from '../src/utils/aiTools.js'
import { toolBriefResult } from '../src/utils/aiToolUsage.js'
import { taskDisplayName } from '../src/utils/colors.js'
import { getStatsRange } from '../src/utils/statsRange.js'
import { traceUnitsToNs } from '../src/utils/timeFormat.js'
import { cursorRangeForCursors } from '../src/utils/traceCompare.js'

const {
  baselineScoreFinding,
  challengeConclusionTool,
  checkBudgetFinding,
  correlateTaskEvents,
  detectPriorityInversionHost,
  findCriticalPathTask,
  gatherSimulationInputs,
  investigateFinding,
  manageHypothesesTool,
  queryRawMetric,
  verifyClaimTool,
  whatIfEstimate,
} = aiTools

const RUNNER = '\x001\x00Runner'
const CS = '\x0014\x00CS'

const sti = (time, note, target = 'mutex') => ({ time, core: 'Core_0', target, event: 'trigger', note })

function makeTrace({ stiEvents = [], runner = [[0, 100], [400, 500], [500, 600]], ...more } = {}) {
  const segs = (task, spans) => spans.map(([start, end]) => ({ task, start, end, core: 'Core_0' }))
  return {
    timeScale: 'us', tasks: [RUNNER, CS], stiEvents, timeMin: 0, timeMax: 10_000_000,
    taskRepr: new Map([[RUNNER, 'Runner[1]'], [CS, 'CS[14]']]),
    segByMergeKey: new Map([[RUNNER, segs('Runner[1]', runner)], [CS, segs('CS[14]', [[100, 400]])]]),
    ...more,
  }
}

const blockedOf = out => out.data.events.find(e => e.kind === 'blocking')

describe('what belongs to a task', () => {
  it('finds the sync events of a small id', () => {
    const trace = makeTrace({ stiEvents: [
      sti(1, 'create 0x800148b1'),
      sti(2, '7 tid:1', 'interval_start'),
      sti(3, '7 tid:11', 'interval_start'),
      sti(4, 'suspend Runner[1]', 'task'),
      sti(5, 'delete CS[14]', 'task'),
      sti(6, '7 tid:0x1', 'interval_stop'),
    ] })
    const times = task => queryRawMetric(trace, task, 'sync').data.events.map(e => e.time)
    assert.deepEqual(times('Runner[1]'), [2, 4, 6])
    assert.deepEqual(times('14'), [5])
  })

  it('finds the findings that mention the task', () => {
    const lines = ['Runner[1] is slow', 'took 1100 us', 'CS[14] fine', 'jump:1013290',
      'task runner waits', 'Runner[12] too']
    const out = queryRawMetric(makeTrace(), 'Runner[1]', 'findings', { findingsText: lines.join('\n') })
    assert.deepEqual(out.data.rows, [lines[0], lines[4]])
  })

  it('is found by the name that the trace writes, "[core/id]name"', () => {
    const trace = makeTrace({
      stiEvents: [sti(1, 'suspend CS[14]', 'task'), sti(2, '7 tid:14', 'interval_start'), sti(3, 'suspend Runner[1]', 'task')],
      taskRepr: new Map([[RUNNER, '[0/1]Runner'], [CS, '[0/14]CS']]),
      tasks: ['[0/1]Runner', '[0/14]CS'],
    })
    for (const task of ['CS', 'CS[14]', '[0/14]CS']) {
      assert.equal(queryRawMetric(trace, task, 'sync').data.count, 2, task)
      const { data } = queryRawMetric(trace, task, 'findings', { findingsText: 'CS[14] is slow\nRunner[1] too' })
      assert.deepEqual(data.rows, ['CS[14] is slow'], task)
      assert.equal(aiTools.periodicityTraceContext(trace, task).task, 'CS[14]')
    }
  })
})

describe('correlated events', () => {
  it('are counted in full, also when the list is cut', () => {
    const runner = Array.from({ length: 60 }, (_, i) => [i * 10, i * 10 + 10]) // no gaps
    const out = correlateTaskEvents(makeTrace({ runner }), 'Runner[1]')
    assert.equal(out.data.events.length, 40)
    assert.equal(out.data.truncated, true)
    assert.ok(out.data.count >= 60)
    assert.equal(out.message, `${out.data.count} correlated event(s) for Runner[1] (truncated)`)
    assert.ok(toolBriefResult('correlate_events', out).startsWith(`${out.data.count} events`))
    const few = correlateTaskEvents(makeTrace(), 'Runner[1]').data
    assert.deepEqual([few.count, few.truncated], [few.events.length, false])
  })
})

describe('off-CPU gaps', () => {
  it('are shown where the task was off the CPU', () => {
    const gap = queryRawMetric(makeTrace(), 'Runner[1]', 'blocking').data.gaps[0]
    assert.deepEqual(gap, { time: 400, start: 100, gap: 300 })
    const blocked = blockedOf(correlateTaskEvents(makeTrace(), 'Runner[1]'))
    assert.deepEqual([blocked.start, blocked.stop], [100, 400])
  })

  it('may begin before the cursors', () => {
    const blocked = blockedOf(correlateTaskEvents(makeTrace(), 'Runner[1]', { lo: 300, hi: 600 }))
    assert.deepEqual([blocked.time, blocked.start, blocked.stop], [300, 100, 400])
  })

  it('may begin at time zero', () => {
    const trace = makeTrace({ runner: [[-5, 0], [400, 500]] })
    const blocked = blockedOf(correlateTaskEvents(trace, 'Runner[1]'))
    assert.deepEqual([blocked.start, blocked.stop], [0, 400])
  })

  it('are kept when they end near the asked time', () => {
    const out = buildCorrelationTimeline([
      { time: 1000, stop: 9000, kind: 'blocking' },
      { time: 1000, stop: 2000, kind: 'execution' },
    ], { aroundTime: 9100, window: 200 })
    assert.deepEqual(out.events.map(e => e.kind), ['blocking'])
  })

  it('are on the critical path of a time inside them', () => {
    const trace = makeTrace({ runner: [[0, 100], [20_000, 40_000]] })
    for (const [timestamp, kind] of [[10_000, 'blocking'], [30_000, 'execution']]) {
      const out = findCriticalPathTask(trace, 'Runner[1]', { timestamp })
      assert.ok(out.ok, out.message)
      assert.deepEqual(out.data.path.map(p => p.kind), [kind])
    }
  })
})

describe('critical path around a time', () => {
  it('runs forward', () => {
    const events = [400, 900, 1100, 1300, 1900]
      .map(time => ({ time, kind: 'sync', detail: String(time) }))
    const out = buildCriticalPath(events, { timestamp: 1200, limit: 4 })
    assert.deepEqual(out.path.map(p => p.time), [900, 1100, 1300, 1900])
  })

  it('finds events after the first 40 rows of a busy task', () => {
    // More than fit on the call stack as arguments of one push().
    const runner = Array.from({ length: 200_000 }, (_, i) => [i * 1000, i * 1000 + 100])
    const trace = makeTrace({ runner, timeMax: 200_000_000 })
    for (const at of [100_000, 190_000]) {
      const out = findCriticalPathTask(trace, 'Runner[1]', { timestamp: at })
      assert.ok(out.ok, out.message)
      const times = out.data.path.map(p => p.time)
      assert.ok(times.includes(at))
      assert.ok(Math.max(...times.map(t => Math.abs(t - at))) <= 3000)
    }
    // Too many events in the window, or no window: the nearest ones.
    for (const window of [0, 150_000]) {
      const { data } = correlateTaskEvents(trace, 'Runner[1]', { aroundTime: 150_000, window })
      const times = data.events.map(e => e.time)
      assert.equal(data.truncated, true)
      assert.deepEqual(times, [...times].sort((a, b) => a - b))
      assert.ok(Math.max(...times.map(t => Math.abs(t - 150_000))) < 15_000)
    }
    // What the model is shown stays short.
    const shown = queryRawMetric(trace, 'Runner[1]', 'execution').data
    assert.deepEqual([shown.slices.length, shown.truncated], [40, true])
  })
})

describe('what-if', () => {
  const parsed = (text, task = '') => {
    const action = parseWhatIfChange(text, task)
    return [action.kind, action.core ?? action.factor ?? null]
  }

  it('is not misled by names and parts of words', () => {
    for (const [text, task, want] of [
      ['reduce spinlock contention 50% for Net[3]', '', ['reduce_contention', 0.5]],
      ['reduce spinlock wait 30%', '', ['reduce_contention', 0.3]],
      ['reduce blocking by 30%', '', ['reduce_contention', 0.3]],
      ['raise priority of Ping[5]', '', ['priority', null]],
      ['raise priority of Pin', 'Pin[5]', ['priority', null]],
      ['reduce migrations 50% for Block[4]', '', ['reduce_migration', 0.5]],
      ['reduce migrations of Lock', 'Lock', ['reduce_migration', 0.5]],
      ['reduce migrations by 80%', '', ['reduce_migration', 0.8]],
      ['pin Pin[3] to core 1', 'Pin[3]', ['pin', 1]],
      ['pin to core 1', 'Pin[3]', ['pin', 1]],
      ['raise the clock speed', '', ['unknown', null]],
    ]) assert.deepEqual(parsed(text, task), want, text)
  })

  it('takes the core only from words that name one', () => {
    for (const [text, core] of [
      ['pin Worker-2 to core 1', 1], ['pin X from core 0 to core 1', 1],
      ['pin CS[7] to Core_3', 3], ['pin CS[7] on c3', 3], ['pin to 2', 2],
      ['bind CS[7] to CPU1', 1], ['pin 9 to preferred core', null],
      ['pin CS[7] and cut its load to 50%', null], ['pin CS[7] to 2 cores', null],
    ]) assert.deepEqual(parsed(text), ['pin', core], text)
  })

  it('rejects a core that the trace does not have', () => {
    const coreUtils = [['Core_0', 40], ['Core_1', 60]]
    const out = simulateWhatIf({ change: 'pin CS[7] to core 50', coreUtils })
    assert.equal(out.ok, false)
    assert.equal(out.message, 'No core 50 in this trace (cores: 0, 1)')
    assert.equal(simulateWhatIf({ change: 'pin CS[7] to core 1', coreUtils }).ok, true)
  })

  it('runs the experiments for a task named Ping', () => {
    const { experiments } = runOptimizationExperiments({
      task: 'Ping[5]',
      slices: [{ start: 0, stop: 100, duration: 100, core: 'Core_0' }],
      migrations: [0, 1, 2, 3].map(time => ({ time })),
      blockingGaps: [{ gap: 1000 }],
      coreUtils: [['Core_0', 40], ['Core_1', 60]],
    })
    const byChange = Object.fromEntries(experiments.map(e => [e.change, e]))
    const cut = byChange['reduce mutex contention 50% for Ping[5]']
    assert.equal(cut.simulated.blocking_ns, 500)
    assert.equal(cut.deltas.load_balance_score, 0)
    assert.equal(byChange['reduce migrations 50% for Ping[5]'].simulated.migrations, 2)
  })

  it('counts all rows of a busy task', () => {
    const trace = makeTrace({
      runner: Array.from({ length: 200 }, (_, i) => [i * 1000, i * 1000 + 100]),
      migrationsByMk: new Map([[RUNNER, Array.from({ length: 199 }, (_, i) => (
        { ns: (i + 1) * 1000, fromCore: `Core_${i % 2}`, toCore: `Core_${(i + 1) % 2}` }))]]),
    })
    const inputs = gatherSimulationInputs(trace, 'Runner[1]')
    assert.equal(inputs.blockingGaps.length, 199)
    const { baseline } = whatIfEstimate('reduce migrations 50%', inputs).data
    assert.deepEqual([baseline.migrations, baseline.slices], [199, 200])
  })

  it('gives the blocking time in ns', () => {
    // The trace is timed in µs; Runner[1] is off the CPU for 300 µs.
    const { blockingGaps } = gatherSimulationInputs(makeTrace(), 'Runner[1]')
    const out = simulateWhatIf({
      change: 'reduce mutex contention 50%', task: 'Runner[1]', blockingGaps,
    })
    assert.equal(out.baseline.blocking_ns, 300_000)
    assert.equal(out.deltas.blocking_ns, -150_000)
    assert.equal(out.deltas.cost, -0.15)
  })
})

describe('the Evidence panel', () => {
  const finding = { title: 'Core thrashing', severity: 'warning', text: 'CS[14] migrates' }

  it('lists only the tools that ran', () => {
    const res = investigateFinding([finding])
    assert.ok(res.data.suggested_tools.length)
    const { investigation_case: found } = extractEvidencePanelPayload('investigate', res)
    assert.deepEqual(found.tools_executed, ['investigate'])
    assert.deepEqual(found.tool_usage.calls.map(c => [c.name, c.ok]), [['investigate', true]])
  })

  it('names the main regression', () => {
    const conclusion = migrations => extractEvidencePanelPayload('compare_performance', {
      ok: true, data: comparePerformanceMetrics({ migrations: 100 }, { migrations }),
    }).conclusion
    assert.equal(conclusion(200), 'Migrations (total)')
    assert.equal(conclusion(100), 'Performance comparison')
  })

  it('keeps a bar in a note in its cell', () => {
    const md = formatEvidencePanelMarkdown({
      conclusion: 'c',
      evidence: [{ label: 'sync: rx|tx', time: 5, task: 'A[1]', core: 'Core_0' }],
      checks: [{ label: 'a|b', status: 'pass', detail: 'c|d' }],
    }, 'English')
    const rows = [...markdownToSafeHtml(md).matchAll(/<tr[^>]*>(.*?)<\/tr>/gs)]
      .map(([, row]) => [...row.matchAll(/<td[^>]*>(.*?)<\/td>/gs)].map(([, td]) => td.replace(/<[^>]+>/g, '')))
    const event = rows.find(r => r[1] === 'sync: rx|tx')
    assert.deepEqual(event?.slice(2), ['A[1]', 'Core_0'])
    const check = rows.find(r => r[0] === 'a|b')
    assert.equal(check?.length, 2)
    assert.match(check[1], /c\|d$/)
  })

  it('is told which findings exist when the id is unknown', () => {
    const res = investigateFinding([finding], 'nosuch')
    assert.equal(res.ok, false)
    assert.equal(res.data.findings.length, 1)
    assert.equal(res.message, `No finding matching 'nosuch' (known: ${res.data.findings[0].id})`)
    assert.equal(investigateFinding([], 'nosuch').message, 'No Analysis Findings in scope')
  })
})

describe('the stored baseline', () => {
  it('is found under the raw name of a task', () => {
    const old = { version: 2, samples: 2, tasks: { '[0/14]CS': { wcet_us: { n: 2, mean: 10, m2: 2 } } } }
    const snapshot = { tasks: { 'CS[14]': { wcet_us: 100 } } }
    assert.equal(scoreAgainstBaseline(old, snapshot).flagged.length, 1)
    const { tasks } = updateBaselineProfile(old, snapshot)
    assert.deepEqual(Object.keys(tasks), ['[0/14]CS'])
    assert.equal(tasks['[0/14]CS'].wcet_us.n, 3)
  })
})

/** The rows of check_budget are measured when the model gives none. */
describe('a budget check', () => {
  const check = (budgets, trace = makeTrace()) => checkBudgetFinding(null, budgets, { trace })

  it('uses the longest slice and wait', () => {
    for (const name of ['CS[14]', 'cs[14]', 'CS', '14']) {
      const { data } = check({ [name]: { wcet_us: 250 } })
      assert.equal(data.violations, 1, name)
      assert.equal(data.tasks[0].task, 'CS[14]')
    }
    const { data } = check({ 'Runner[1]': { wcet_us: 100, blocking_us: 299 } })
    assert.deepEqual(Object.fromEntries(data.tasks[0].checks.map(c => [c.metric, c.status])),
      { wcet_us: 'pass', blocking_max_us: 'fail' })
  })

  it('compares in µs', () => {
    const { data } = check({ 'CS[14]': { wcet_us: 299_000 } }, makeTrace({ timeScale: 'ms' }))
    assert.equal(data.violations, 1)
  })

  it('says what was not measured', () => {
    const out = check({ 'CS[14]': { response_us: 5 }, Nope: { wcet_us: 1 } })
    assert.deepEqual(out.data.not_measured, ['Nope (no such task)', 'CS[14] response_us'])
    assert.match(out.message, /CS\[14\] response_us/)
    assert.equal(check({ 'CS[14]': 5 }).ok, true)
  })

  it('says which budgets have no limit', () => {
    for (const bad of [100, { wcet: 100 }, { wcet_us: 'fast' }, {}]) {
      const out = check({ 'CS[14]': bad })
      assert.deepEqual(out.data.budgets_without_limit, ['CS[14]'])
      assert.equal(out.data.budgets_applied, false)
      assert.match(out.message, /not checked, no limit given: CS\[14\] \(a budget is an object with wcet_us, /)
    }
    let { data } = check({ 'CS[14]': { wcet_us: 250 }, 'Runner[1]': 100 })
    assert.deepEqual(data.budgets_without_limit, ['Runner[1]'])
    assert.equal(data.budgets_applied, true)
    assert.equal(data.violations, 1)
    ;({ data } = check({ 'Runner[1]': { blocking_us: 299 } }))
    assert.ok(!('budgets_without_limit' in data))
  })

  it('keeps the values of the model', () => {
    const out = checkBudgetFinding(
      [{ task: 'CS[14]', wcet_us: 7 }], { 'CS[14]': { wcet_us: 8 } }, { trace: makeTrace() })
    assert.equal(out.data.violations, 0)
    assert.equal(out.data.tasks.length, 1)
  })
})

describe('a comparison of two tabs', () => {
  it('tells the model which one is the baseline', () => {
    const tools = aiTools.aiViewerTools().map(t => t.function)
      .filter(f => ['compare_performance', 'regression_explain'].includes(f.name))
    assert.equal(tools.length, 2)
    for (const { parameters: { properties } } of tools) {
      assert.match(properties.tab_a.description, /^Baseline A tab/)
      assert.match(properties.tab_b.description, /^Candidate B tab/)
    }
  })
})

/** What verify_claim says is what the Evidence panel shows. */
describe('a verified claim', () => {
  const findings = [{ title: 'Excessive core migration', text: 'CS[14] migrates' }]
  const panelFor = (claim, prev = null) => mergeEvidencePanelPayload(prev, extractEvidencePanelPayload(
    'verify_claim', verifyClaimTool(claim, { findings, evidence: [100] })))
  const strong = () => mergeEvidencePanelPayload(null, extractEvidencePanelPayload('find_critical_path', {
    ok: true,
    data: { task: 'CS[14]', path: [
      { time: 1, detail: 'Core migration: a', kind: 'migration' },
      { time: 2, detail: 'Sync / mutex: b', kind: 'sync' },
    ] },
  }))

  it('that is rejected', () => {
    const prev = strong()
    assert.equal(conclusionStatusFromPayload(prev), 'correlated')
    const panel = panelFor('Mutex contention stalls Low', prev)
    assert.equal(panel.conclusion, 'Rejected: Mutex contention stalls Low')
    assert.equal(panel.verification.verdict, 'rejected')
    assert.match(panel.verification.reason, /not mutex/)
    assert.equal(panel.validation.ok, false)
    assert.equal(panel.evidence_score, prev.evidence_score)
    assert.equal(panel.evidence_quality.flags.metric_correlation, false)
    assert.notEqual(conclusionStatusFromPayload(panel), 'confirmed')
    const text = formatEvidencePanelMarkdown(panel, 'English')
    assert.match(text, /\| evidence lookup \| Not observed/)
    assert.match(text, /\| agrees with findings \| Not observed/)
    assert.doesNotMatch(text, /Performance comparison/)
  })

  it('keeps its verdict after later tools and the final reply', () => {
    let panel = panelFor('Mutex contention stalls Low', strong())
    panel = mergeEvidencePanelPayload(panel, extractEvidencePanelPayload(
      'challenge_conclusion', challengeConclusionTool('Mutex', { findings })))
    panel.validation = { ok: true }
    panel.evidence_quality = { band: 'strong', flags: { direct_evidence: true } }
    assert.equal(conclusionStatusFromPayload(panel), 'suspected')
    // New evidence of its own, or a claim that holds, ends it.
    assert.equal(mergeEvidencePanelPayload(panel, strong()).verification, undefined)
    panel = panelFor('CS migrates', panel)
    assert.equal(panel.verification.verdict, 'confirmed')
    assert.equal(panel.validation.ok, true)
    assert.equal(conclusionStatusFromPayload(panel), 'confirmed')
  })
})

describe('priority inversion', () => {
  it('is found for the low and for the medium task', () => {
    const low = '\x003\x00Low'
    const trace = makeTrace({ priorityEpisodes: [{
      mk: low, startNs: 1000, stopNs: 3000, inherited: true, inversionSuspect: true,
      mediumTasks: ['CS[14]'], pattern: 'L/M/H (CS[14])', basePri: 1, peakPri: 3,
    }] })
    trace.tasks.push(low)
    trace.taskRepr.set(low, '[0/3]Low').set(CS, '[1/14]CS')
    for (const [task, count] of [['', 1], ['CS[14]', 1], ['CS', 1], ['Low[3]', 1],
      ['Runner[1]', 0], ['nobody', 0]]) {
      const { data } = detectPriorityInversionHost(trace, [], { task })
      assert.equal(data.count, count, task)
      if (count) assert.equal(data.inversions[0].low, 'Low[3]')
    }
  })
})

describe('task names in findings', () => {
  it('keep their spaces and hyphens', () => {
    const findings = appendWcetAnomalyFinding([], [['Tmr Svc[3]', 1, 9, 9], ['net-rx[4]', 1, 8, 9]])
    assert.equal(detectAnomalies(findings).anomalies[0].task, 'Tmr Svc[3]')
    assert.match(JSON.stringify(planInvestigation(findings)), /"Tmr Svc\[3\]"/)
    const { edges } = buildTaskDependencyGraph(findings)
    assert.deepEqual(edges.map(e => [e.from, e.to]), [['Tmr Svc[3]', 'net-rx[4]']])
  })

  it('are one word in a sentence', () => {
    for (const [text, task] of [['CS[28] blocked by High[268]', 'CS[28]'],
      ['Mutex held by net-rx[4]', 'net-rx[4]'],
      ['Core[1] runs Worker[0x8]', 'Worker[0x8]']]) {
      assert.equal(detectAnomalies([{ title: 'x', text }]).anomalies[0].task, task)
    }
    assert.equal(parseWhatIfChange('First, raise priority of CS[28].').task, 'CS[28]')
  })
})

describe('tool results', () => {
  it('say how many events there were', () => {
    const trace = makeTrace({ stiEvents: Array.from({ length: 100 }, (_, i) => sti(i, 'suspend Runner[1]', 'task')) })
    const result = queryRawMetric(trace, 'Runner[1]', 'sync')
    assert.equal(result.data.events.length, 40)
    assert.equal(toolBriefResult('query_raw_metric', result), '100 events')
  })

  it('come from the query that is suggested for a finding without a task', () => {
    const finding = { title: 'Core Utilization balance', text: 'Load Balance Score 90%' }
    const args = investigateFinding([finding]).data.suggested_tools
      .find(t => t.name === 'query_raw_metric').arguments
    const findingsText = `Findings\n\n1. [INFO] Load\n${'x\n'.repeat(50)}`
    const out = queryRawMetric(makeTrace(), args.task, args.metric, { findingsText })
    assert.ok(out.ok, out.message)
    assert.deepEqual([out.data.rows.length, out.data.count, out.data.truncated], [40, 52, true])
    assert.equal(queryRawMetric(makeTrace(), '*', 'execution').ok, false)
  })

  it('advance a plan whose steps are named after tools', () => {
    const plan = { goal: 'g', steps: ['compare_performance', 'regression_explain', 'export_report']
      .map(id => ({ id, label: id, status: 'pending' })) }
    assert.deepEqual(markPlanStepsFromTools(plan, ['compare_performance']).steps.map(s => s.status),
      ['done', 'active', 'pending'])
    assert.equal(markPlanStepsFromTools(null, ['investigate']).steps.length,
      defaultInvestigationPlan().steps.length)
  })
})

describe('AI tools run by App.vue', () => {
  const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
  const findings = [{ title: 'Blocking latency', severity: 'warning',
    text: 'CS[14] block, priority inherit', evidence: [{ time: 5 }] }]

  function host({ payload = null, cursors = [], scopeToCursors = true } = {}) {
    const names = ['onAiExecuteTools', 'aiCurrentHypotheses', 'aiCurrentInvestigation', 'dispatchAiTool']
    const code = names.map(name => new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(app)[0]).join('\n')
    const panel = { payload, getEvidencePayload: () => panel.payload }
    const scope = {
      ...aiTools, getStatsRange, _aiGuiUndo: [], marks: ref([]),
      trace: ref(makeTrace()), cursors: ref(cursors), activeTab: ref({ scopeToCursors }),
      analysisFindings: ref(findings), aiPanelRef: ref(panel),
    }
    const run = new Function(...Object.keys(scope), `${code}\nreturn onAiExecuteTools`)(...Object.values(scope))
    return { panel, run, shown: scope.analysisFindings }
  }

  /** One round of calls; the panel gets the results after it. */
  function round({ panel, run }, calls) {
    const results = run(calls)
    results.forEach((res, i) => {
      const next = extractEvidencePanelPayload(calls[i].name, res)
      if (next) panel.payload = mergeEvidencePanelPayload(panel.payload, next)
    })
    return results
  }
  const markCall = ([hypothesis_id, status]) => (
    { name: 'manage_hypotheses', arguments: { hypothesis_id, status } })
  const mark = (h, changes) => round(h, changes.map(markCall))
  const statuses = ({ panel }) => Object.fromEntries(
    panel.payload.hypotheses_managed.map(h => [h.id, h.status]))

  it('keep the statuses set earlier', () => {
    const start = extractEvidencePanelPayload('investigate', investigateFinding(findings))
    for (const rounds of [
      [[['h1', 'rejected'], ['h2', 'supported']]],
      [[['h1', 'rejected']], [['h2', 'supported']]],
    ]) {
      const h = host({ payload: start })
      for (const changes of rounds) mark(h, changes)
      assert.deepEqual(statuses(h), { h1: 'rejected', h2: 'supported', h3: 'need_evidence' })
    }
  })

  it('keep the statuses at another look at the finding', () => {
    for (const name of ['investigate', 'explain_finding']) {
      const h = host()
      round(h, [{ name: 'investigate', arguments: {} }])
      assert.equal(statuses(h).h1, 'supported')
      mark(h, [['h1', 'rejected']])
      const [, res] = round(h, [markCall(['h2', 'supported']), { name, arguments: {} }])
      assert.deepEqual(res.data.hypotheses.map(x => x.status).slice(0, 2), ['rejected', 'supported'], name)
      const now = statuses(h)
      assert.deepEqual([now.h1, now.h2], ['rejected', 'supported'], name)
      // The same finding of another range starts anew.
      h.shown.value = [{ ...findings[0], text: 'CS[15] block, priority inherit' }]
      round(h, [{ name, arguments: {} }])
      assert.equal(statuses(h).h1, 'supported', name)
    }
  })

  it('report an unknown hypothesis', () => {
    const h = host()
    mark(h, [['h1', 'rejected']])
    const [res] = mark(h, [['h99', 'supported']])
    assert.equal(res.ok, false)
    assert.match(res.message, /^Unknown hypothesis h99 \(known: h1, h2/)
    assert.equal(statuses(h).h1, 'rejected')
  })

  it('use the hypotheses of another finding', () => {
    const current = [{ id: 'h1', hypothesis: 'Uneven core placement', status: 'possible' },
      { id: 'h2', hypothesis: 'Something else', status: 'rejected' }]
    let out = manageHypothesesTool(findings, 'h1', 'supported', { current })
    assert.deepEqual(out.data.hypotheses.map(h => h.status), ['supported', 'rejected'])
    out = manageHypothesesTool(findings, 'h1', 'supported', { findingId: '1', current })
    assert.match(out.data.hypotheses[0].hypothesis, /Off-CPU blocking/)
  })

  it('keep correlated events and the critical path to the cursors', () => {
    // The slice from 400 to 500 reaches into the range.
    for (const [scopeToCursors, first, last] of [[false, 0, 500], [true, 400, 500]]) {
      const { run } = host({ cursors: [450, 550], scopeToCursors })
      const [events, path] = run(['correlate_events', 'find_critical_path']
        .map(name => ({ name, arguments: { task: 'Runner[1]' } })))
      const times = events.data.events.map(e => e.time)
      assert.deepEqual([Math.min(...times), Math.max(...times)], [first, last])
      assert.deepEqual(events.data.scope, scopeToCursors ? { lo: 450, hi: 550 } : undefined)
      assert.deepEqual(path.data.scope, events.data.scope)
    }
  })

  it('measure the budget between the cursors', () => {
    for (const [scopeToCursors, violations] of [[false, 1], [true, 0]]) {
      const { run } = host({ cursors: [350, 550], scopeToCursors })
      const [out] = run([{ name: 'check_budget', arguments: { budgets: { 'CS[14]': { wcet_us: 100 } } } }])
      assert.equal(out.data.violations, violations)
    }
  })

  /** One function of App.vue with the names it uses. */
  function appFunction(name, scope) {
    const code = new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(app)[0]
    return new Function(...Object.keys(scope), `${code}\nreturn ${name}`)(...Object.values(scope))
  }

  it('score the baseline of a task by any of its names', () => {
    const trace = makeTrace()
    trace.taskRepr.set(CS, '[0/14]CS')
    const snapshotOf = appFunction('buildAiTaskMetricsSnapshot', { ...aiTools, taskDisplayName, traceUnitsToNs })
    for (const task of ['CS[14]', 'cs[14]', '14', 'CS', '[0/14]CS']) {
      const snapshot = snapshotOf(trace, task)
      assert.deepEqual(Object.keys(snapshot.tasks), ['CS[14]'], task)
      assert.match(baselineScoreFinding(snapshot, { task }).message, /^3 metric/, task)
    }
  })

  it('explain a regression with the findings of the candidate', () => {
    const tabs = [{ trace: 'base', cursors: [] }, { trace: 'cand', cursors: [30, 10] }]
    const asked = []
    const explain = appFunction('explainAiRegression', {
      ...aiTools, cursorRangeForCursors, appSettings: {},
      analysisFindings: ref([{ title: 'Front problem', severity: 'warning', text: 't' }]),
      resolveAiTabRef: (tab, index) => tabs[tab === '' ? index : Number(tab)],
      compareAiPerformance: () => ({ ok: true, data: { failed: true } }),
      collectTraceAnalysisFindings: (trace, lo, hi) => {
        asked.push([trace, lo, hi])
        return [{ title: 'Candidate problem', severity: 'warning', text: 't' }]
      },
    })
    const { markdown } = explain('', '').data
    assert.match(markdown, /Candidate problem/)
    assert.doesNotMatch(markdown, /Front problem/)
    explain('1', '0')
    assert.deepEqual(asked, [['cand', 10, 30], ['base', null, null]])
  })
})
