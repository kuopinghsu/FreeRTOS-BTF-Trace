import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import {
  assessEvidenceSufficiency,
  buildCausalChain,
  clusterFindings,
  detectContradictions,
  findSimilarInvestigations,
  generateExperimentPlan,
  generateFingerprint,
  planInvestigation,
  recordExperimentOutcome,
  regressionLocalize,
  scoreHypotheses,
  scoreInvestigationMetrics,
  experimentOutcomes,
  loadExperimentOutcomes,
  setExperimentOutcomes,
  suggestScope,
} from '../src/utils/aiPlanner.js'

const findings = [
  {
    id: 'mig1',
    title: 'Migration thrash',
    text: 'CS[22] ping-pong between cores',
    task: 'CS[22]',
    severity: 'error',
    evidence: [{ time: 1060000, label: 'migration: burst' }],
  },
  {
    id: 'dl1',
    title: 'Deadline miss',
    text: 'CS[22] missed deadline after migrations',
    task: 'CS[22]',
    severity: 'error',
  },
]

describe('aiPlanner Phase 1–3', () => {
  it('loads the saved outcomes before recording a new one', () => {
    setExperimentOutcomes([])
    loadExperimentOutcomes('[{"id":"E1","change":"pin"},"junk",{"id":"E2"}]')
    assert.equal(recordExperimentOutcome({ change: 'raise', findings }).outcome.id, 'E3')
    assert.deepEqual(experimentOutcomes().map(r => r.id), ['E1', 'E2', 'E3'])
    // JSON that is not a list says nothing about the saved outcomes.
    loadExperimentOutcomes('{}')
    assert.equal(experimentOutcomes().length, 3)
    for (const nothing of ['', null, '[oops']) {
      setExperimentOutcomes([{ id: 'E1' }])
      loadExperimentOutcomes(nothing)
      assert.deepEqual(experimentOutcomes(), [])
    }
    const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
    assert.match(app, /AI_TOOL_RECORD_EXPERIMENT_OUTCOME\) \{\s+loadSavedExperimentOutcomes\(\)\s+const payload = recordExperimentOutcomeTool/)
  })

  it('plans, scopes, and scores hypotheses', () => {
    setExperimentOutcomes([])
    const plan = planInvestigation(findings, { question: 'Why did CS[22] miss?' })
    assert.equal(plan.ok, true)
    assert.ok(plan.hypotheses.length)
    assert.ok(plan.steps.includes('detect_contradictions'))
    const scope = suggestScope('Why did CS[22] miss its deadline?', findings)
    assert.equal(scope.task, 'CS[22]')
    const hit = detectContradictions(findings, {
      hypothesis: 'Mutex contention causes deadline miss',
      metrics: { execution: 42, blocking: 3, mutex_hold: 0 },
    })
    assert.equal(hit.verdict, 'CONTRADICTED')
    const scored = scoreHypotheses(plan.hypotheses, {
      findings,
      contradictions: [hit],
    })
    assert.ok(scored.length)
    const stop = assessEvidenceSufficiency(findings, {
      toolsRun: ['investigate', 'correlate_events'],
    })
    assert.ok(['STOP INVESTIGATION', 'CONTINUE'].includes(stop.recommendation))
  })

  // The next three: the same cases as tests/test_ai_planner.py.
  it('scopes to the finding that the question names', () => {
    const list = [
      { id: 'a', title: 'Load imbalance with cores', text: 'x', evidence: [{ time: 5 }] },
      { id: 'b', title: 'Blocked', text: 'LP[1] waits for High[3]' },
      { id: 'c', title: 'Blocked', text: 'High[3] waits', evidence: [{ time: 70 }] },
      { id: 'd', title: 'Long slice', text: 'HLP[1] (n=2)' },
    ]
    for (const [question, want] of [
      ['What is wrong with High[3]?', ['c', 'High[3]', 70]],
      ['why does HLP[1] run so long?', ['d', 'HLP[1]', null]],
      ['why LP[1]?', ['b', 'LP[1]', null]],
      // Without a task: the words, but not the common ones.
      ['What is with this long slice?', ['d', 'HLP[1]', null]],
      ['What is wrong with it?', ['a', '', 5]],
    ]) {
      const scope = suggestScope(question, list)
      assert.deepEqual([scope.finding_id, scope.task, scope.time_lo], want, question)
    }
    // A task that only the list of another finding mentions.
    const scope = suggestScope('Why High[3]?', list.slice(0, 2))
    assert.deepEqual([scope.finding_id, scope.task], ['b', 'High[3]'])
    assert.deepEqual(scope.related_tasks, ['LP[1]'])
  })

  it('does not find patterns inside other words', () => {
    for (const [text, want] of [
      ['missed≈5. Investigate large TICK gaps', ['tick']],
      ['why is latency high', []],
      ['p99 above the threshold', []],
      ['Largest blocking of CS[1]', ['blocking']],
      ['clock drift', []],
      ['This is deadline-to-handler lateness, including interrupt masking.', ['preemption']],
      ['Spinlock held, holding mutex', ['mutex', 'blocking']],
      ['Deadlock, unlock missing', ['mutex']],
      ['CS[22] missed its deadline', ['deadline']],
      ['why does CS[22] run late?', ['deadline']],
    ]) {
      const { counts } = generateFingerprint([{ title: '', text }])
      assert.deepEqual(Object.keys(counts).filter((k) => counts[k]), want, text)
    }
  })

  it('takes a measured zero for a value', () => {
    let hit = detectContradictions([{ title: 'Mutex contention' }], {
      hypothesis: 'mutex contention', metrics: { mutex_hold: 0, execution: 50, blocking: 0 },
    })
    assert.equal(hit.verdict, 'CONTRADICTED')
    assert.equal(hit.reasons.length, 2)
    // A missing value still falls back to the other key.
    for (const [hold, verdict] of [[0, 'CONTRADICTED'], [7, 'INSUFFICIENT']]) {
      hit = detectContradictions([], {
        hypothesis: 'mutex contention', metrics: { mutex_hold: null, hold },
      })
      assert.equal(hit.verdict, verdict)
    }
  })

  it('fingerprints, clusters, and learns experiment outcomes', () => {
    setExperimentOutcomes([])
    const cl = clusterFindings(findings)
    assert.ok(cl.incidents[0].count >= 1)
    const fp = generateFingerprint(findings)
    assert.ok(['HIGH', 'MEDIUM'].includes(fp.scheduling.migration))
    const rec = recordExperimentOutcome({
      change: 'pin CS[22] to Core_0',
      predicted: 'migrations -50%',
      actual: 'migrations -50%',
      findings,
    })
    assert.equal(rec.outcome.quality, 'GOOD')
    const sim = findSimilarInvestigations(findings)
    assert.deepEqual(sim.matches.map(m => m.id), ['E1'])
    const chain = buildCausalChain(findings)
    assert.ok(chain.edges.length)
    assert.match(chain.disclaimer, /causation/i)
    const loc = regressionLocalize(
      { execution: 131, migrations: 10 },
      { execution: 100, migrations: 3 },
      { findings },
    )
    assert.match(loc.likely_mechanism, /migration/)
    const plan = generateExperimentPlan(findings)
    assert.ok(plan.experiments.length)
  })

  it('returns Phase 3 investigation metrics', () => {
    const m = scoreInvestigationMetrics({
      expected: { tasks: ['CS[22]'] },
      actualConclusion: 'CS[22] migration thrash',
      tools: ['plan_investigation', 'detect_contradictions', 'assess_evidence_sufficiency'],
      passed: true,
      findingScore: 80,
    })
    for (const key of [
      'evidence_efficiency', 'investigation_cost', 'false_confidence',
      'falsification_quality', 'scope_accuracy', 'stop_efficiency',
    ]) {
      assert.ok(key in m, key)
    }
  })
})
