import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  EV_AUTHOR_AI,
  EV_AUTHOR_USER,
  EV_KIND_MEASURED,
  EV_SOURCE_AI,
  EV_SOURCE_STATISTICS,
  EV_SOURCE_USER,
  addEvidence,
  applyEvidenceEdit,
  detectBrokenReferences,
  dumpInvestigation,
  evidenceNavTargets,
  evidenceScopeRestorePlan,
  guardEvidenceChanges,
  investigationSections,
  loadInvestigation,
  newInvestigation,
  normalizeEvidenceCard,
  updateEvidenceExplanation,
} from '../src/utils/investigationNotebook.js'

function measuredInv() {
  let inv = newInvestigation({ title: 'Q', traceIdentity: { hash: 'abc', file: 'run.btf' } })
  inv = addEvidence(inv, {
    title: '120 migrations', role: 'supporting', source: EV_SOURCE_STATISTICS,
    kind: EV_KIND_MEASURED, author: 'btfviewer', value: 120, unit: 'migrations', task: 'CS[28]',
    refs: [{ kind: 'metric', metric: 'migrations' }, { kind: 'range', range: { start: 100, end: 900 } }],
    bookmarkId: 'e1', createdAt: '2026-09-08T00:00:00',
  })
  return inv
}

describe('evidence card provenance', () => {
  it('AI-authored card is never measured', () => {
    const c = normalizeEvidenceCard(
      { source: EV_SOURCE_AI, kind: 'measured', author: 'user' },
      { refs: [{ kind: 'metric', metric: 'x' }] },
    )
    assert.equal(c.author, EV_AUTHOR_AI)
    assert.notEqual(c.kind, EV_KIND_MEASURED)
  })

  it('measured needs a measured ref', () => {
    const c = normalizeEvidenceCard(
      { source: EV_SOURCE_STATISTICS, kind: 'measured', author: 'user' },
      { refs: [{ kind: 'entity', entity: 'CS[28]' }] },
    )
    assert.notEqual(c.kind, EV_KIND_MEASURED)
  })

  it('user note has no kind', () => {
    const c = normalizeEvidenceCard({ source: EV_SOURCE_USER, author: 'user' }, { refs: [] })
    assert.equal(c.kind, '')
    assert.equal(c.source, EV_SOURCE_USER)
  })

  it('AI provenance is kept and cleaned', () => {
    const card = normalizeEvidenceCard({
      source: EV_SOURCE_AI,
      ai_provenance: { model: 'm1', provider: null, source_evidence_ids: ['e1', 2], api_key: 'k' },
    })
    assert.deepEqual(card.ai_provenance, { model: 'm1', provider: '', source_evidence_ids: ['e1', '2'] })
    assert.deepEqual(normalizeEvidenceCard(card), card)
    for (const raw of [
      { source: EV_SOURCE_AI }, { source: EV_SOURCE_AI, ai_provenance: 'x' },
      { source: EV_SOURCE_USER, ai_provenance: { model: 'm1' } },
    ]) {
      assert.ok(!('ai_provenance' in normalizeEvidenceCard(raw)))
    }
  })
})

describe('explanation status', () => {
  it('an open check does not support an explanation', () => {
    const status = (...links) => {
      const secs = investigationSections({
        schema: 'btf-viewer-investigation/2',
        bookmarks: [
          { id: 's1', type: 'supporting', title: 'measured' },
          { id: 'h1', type: 'hypothesis', title: 'a guess' },
          { id: 'v1', type: 'verification', title: 'measure it' },
        ],
        links: links.map(([from, relation]) => ({ from, to: 'h1', relation })),
      })
      return secs.find(s => s.id === 'hypotheses').items[0].status
    }
    assert.equal(status(['v1', 'verifies']), 'open')
    assert.equal(status(['v1', 'verifies'], ['s1', 'supports']), 'supported')
    assert.equal(status(['s1', 'verifies']), 'supported')
    assert.equal(status(['v1', 'contradicts']), 'contradicted')
  })
})

describe('protected fields', () => {
  it('rejects protected fields on a measured card', () => {
    const { allowed, rejected } = guardEvidenceChanges(
      { kind: EV_KIND_MEASURED, value: 120, unit: 'migrations' },
      { value: 999, unit: 'x', hypothesis_id: 'h1', note: 't' },
    )
    assert.deepEqual(rejected.sort(), ['unit', 'value'])
    assert.deepEqual(Object.keys(allowed).sort(), ['hypothesis_id', 'note'])
  })

  it('apply edit keeps measured values exactly', () => {
    const { inv, rejected } = applyEvidenceEdit(measuredInv(), 'e1', {
      value: 0, unit: 'bogus', note: 'my read of it',
    })
    const b = inv.bookmarks.find(x => x.id === 'e1')
    assert.equal(b.evidence.value, 120)
    assert.equal(b.evidence.unit, 'migrations')
    assert.equal(b.note, 'my read of it')
    assert.deepEqual(rejected.sort(), ['unit', 'value'])
  })

  it('update explanation touches only note', () => {
    const inv = updateEvidenceExplanation(measuredInv(), 'e1', 'explanation')
    const b = inv.bookmarks.find(x => x.id === 'e1')
    assert.equal(b.note, 'explanation')
    assert.equal(b.evidence.value, 120)
  })

  it('cannot promote a note to measured', () => {
    const { allowed, rejected } = guardEvidenceChanges({ kind: '' }, { kind: 'measured' })
    assert.ok(rejected.includes('kind'))
    assert.deepEqual(allowed, {})
  })
})

describe('stale + nav + reload', () => {
  it('stale evidence stays visible', () => {
    const inv = measuredInv()
    const broken = detectBrokenReferences(inv, { currentIdentity: { hash: 'DIFFERENT' } })
    const secs = Object.fromEntries(investigationSections(inv, { broken }).map(s => [s.id, s]))
    assert.equal(secs.evidence.items.length, 1)
    assert.equal(secs.evidence.items[0].stale, true)
  })

  it('nav targets resolve from refs', () => {
    const nav = evidenceNavTargets({ refs: [
      { kind: 'metric', metric: 'migrations' },
      { kind: 'range', range: { start: 10, end: 20 } },
      { kind: 'evidence', time: 1500 },
    ] })
    assert.equal(nav.stats_metric, 'migrations')
    assert.deepEqual(nav.range, [10, 20])
    assert.equal(nav.jump, 1500)
  })

  it('measured fields survive export/reload', () => {
    const once = dumpInvestigation(measuredInv())
    assert.equal(dumpInvestigation(loadInvestigation(once)), once)
    assert.equal(loadInvestigation(once).bookmarks[0].evidence.value, 120)
  })
})

describe('§P1 restore evidence scope', () => {
  const card = (start, end) => addEvidence(newInvestigation(), {
    title: 'e', role: 'supporting', source: EV_SOURCE_STATISTICS, kind: 'derived',
    scope: { start, end },
  }).bookmarks[0].evidence

  it('null without a stored scope', () => {
    assert.equal(evidenceScopeRestorePlan({ source: 'x' }), null)
    assert.equal(evidenceScopeRestorePlan(null), null)
  })
  it('null when scope already matches current', () => {
    assert.equal(
      evidenceScopeRestorePlan(card(100, 900), { currentScope: { start: 100, end: 900 } }),
      null)
  })
  it('plan lists the three changes for the preview', () => {
    const plan = evidenceScopeRestorePlan(card(100, 900), {
      currentScope: { start: 0, end: 50 }, fmt: (v) => `${v}us`,
    })
    assert.deepEqual([plan.start, plan.end], [100, 900])
    assert.match(plan.summary, /100us/)
    assert.equal(plan.changes.length, 3)
    assert.match(plan.changes[0], /^Place C1–C2/)
    assert.match(plan.changes[2], /Limit Statistics/)
  })
})

describe('legacy migration', () => {
  it('v1 evidence bookmarks gain a provenance card', () => {
    const loaded = loadInvestigation({
      schema: 'btf-viewer-investigation/1',
      trace_identity: { hash: 'h1' },
      bookmarks: [
        { id: 'o', type: 'observation', title: 'bare note' },
        { id: 's', type: 'supporting', title: 'measured', refs: [{ kind: 'finding', rule_id: 'thrash' }] },
        { id: 'h', type: 'hypothesis', title: 'a guess' },
      ],
    })
    const byId = Object.fromEntries(loaded.bookmarks.map(b => [b.id, b]))
    assert.equal(byId.o.evidence.source, EV_SOURCE_USER)
    assert.equal(byId.o.evidence.kind, '')
    assert.equal(byId.s.evidence.kind, EV_KIND_MEASURED)
    assert.equal(byId.s.evidence.author, EV_AUTHOR_USER)
    assert.ok(!('evidence' in byId.h))
  })
})
