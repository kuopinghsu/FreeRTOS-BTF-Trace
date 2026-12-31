import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  EVIDENCE_PACKAGE_SCHEMA,
  RESPONSE_CONTRACT,
  buildEvidencePackage,
  estimateTokens,
  evidencePackageSize,
  formatEvidencePackagePreview,
} from '../src/utils/aiEvidencePackage.js'

const SUMMARY = { span_ns: 1_000_000, tasks: 5, load_balance_score: 82, secret_extra: 9 }
const HEALTH = { status: 'caution', issueCount: 1, metricLimitations: ['Core Migrations'] }
const FINDINGS = [{
  rule_id: 'blocking', severity: 'warning', title: 'Long block',
  entities: ['ControlTask'],
  measured_values: [{ name: 'block', value: 50, unit: 'us' }],
}]
const INV = {
  bookmarks: [{ id: 'o1', type: 'observation', title: 'spike', refs: [] }],
  conclusion: 'starved', unresolved_questions: ['why now?'],
}

function pkg(extra = {}) {
  return buildEvidencePackage({
    question: 'Why does ControlTask miss its deadline?',
    scope: 'C1–C2', analysisRange: { start: 100, end: 200 },
    traceName: 'run.btf', traceSummary: SUMMARY, health: HEALTH,
    findings: FINDINGS, investigation: INV, entities: ['ControlTask', 'IDLE'],
    ...extra,
  })
}

describe('buildEvidencePackage', () => {
  it('has a stable shape + evidence ids', () => {
    const p = pkg()
    assert.equal(p.schema, EVIDENCE_PACKAGE_SCHEMA)
    assert.deepEqual(p.response_contract, RESPONSE_CONTRACT)
    assert.equal(p.findings[0].id, 'F1')
    assert.deepEqual(p.analysis_range, { start: 100, end: 200 })
    assert.equal(p.conclusion_so_far, 'starved')
    assert.equal(p.trace_health.issue_count, 1)
  })

  it('whitelists the trace summary keys', () => {
    const p = pkg()
    assert.ok('load_balance_score' in p.trace.summary)
    assert.ok(!('secret_extra' in p.trace.summary))
  })

  it('redacts structured task names consistently', () => {
    const p = pkg({ redactNames: true })
    assert.equal(p.redacted, true)
    assert.equal(p.trace.name, '(redacted)')
    const alias = p.entities[0]
    assert.match(alias, /^task_/)
    assert.equal(p.findings[0].entities[0], alias)
    // Also in what the user wrote, such as the question.
    assert.equal(p.question, `Why does ${alias} miss its deadline?`)
    assert.ok(!JSON.stringify(p).includes('ControlTask'))
  })

  it('redaction reaches the texts', () => {
    const input = {
      question: 'Why is Runner late?', scope: 'Runner[1]', entities: ['CS[13]', 'IDLE'],
      taskNames: ['CS[13]', 'Runner[1]', 'Net[2]', 'Net[3]', 'Logger', 'IDLE'],
      findings: [{
        observation: 'Slow: Runner[1] (Max=3), High load, IDLE short',
        entities: ['Runner[1]'], comparison_basis: 'against CS[13]',
        measured_values: [{ name: 'Max of Runner[1]', value: 3 }],
        limitations: ['no exit of Logger'],
      }],
      investigation: {
        bookmarks: [{
          id: 'observation-runner-1-is-late', type: 'observation',
          title: 'Runner[1] is late', note: 'Net waits for CS',
          refs: [{ kind: 'entity', entity: 'CS', label: 'CS[13]' }],
        }],
        conclusion: 'Logger blocks Runner', unresolved_questions: ['Net[3]?'],
      },
    }
    let p = buildEvidencePackage({ redactNames: true, ...input })
    const everything = JSON.stringify(p) + formatEvidencePackagePreview(p)
    assert.doesNotMatch(everything, /\b(?:Runner|runner|CS|Net|Logger)\b|Task-/)
    const runner = p.findings[0].entities[0]
    const cs = p.entities[0]
    assert.deepEqual(p.entities, [cs, 'IDLE'])
    assert.equal(p.findings[0].observation, `Slow: ${runner} (Max=3), High load, IDLE short`)
    assert.equal(p.question, `Why is ${runner} late?`)
    assert.equal(p.bookmarks[0].title, `${runner} is late`)
    assert.deepEqual(p.bookmarks[0].refs, [{ kind: 'entity', entity: cs, label: cs }])
    // Without the option everything stays as it is.
    p = buildEvidencePackage(input)
    assert.deepEqual(p.bookmarks, input.investigation.bookmarks)
    assert.deepEqual(p.findings[0].measured_values, input.findings[0].measured_values)
  })

  it('sizes + estimates tokens', () => {
    const p = pkg()
    const s = evidencePackageSize(p)
    assert.equal(s.approx_tokens, estimateTokens(p))
    assert.ok(s.bytes > 100)
    assert.equal(s.findings, 1)
  })

  it('preview lists the essentials', () => {
    const txt = formatEvidencePackagePreview(pkg())
    for (const t of ['Question:', 'Range: 100 – 200', 'Trace health: caution', '[F1]', 'tokens']) {
      assert.ok(txt.includes(t), t)
    }
  })

  it('empty inputs are safe', () => {
    const p = buildEvidencePackage({ question: 'q' })
    assert.deepEqual(p.findings, [])
    assert.equal(p.analysis_range, null)
    assert.equal(p.trace_health, null)
  })
})
