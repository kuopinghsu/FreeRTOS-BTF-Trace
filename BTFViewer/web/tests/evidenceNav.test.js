import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  EVIDENCE_GLYPH,
  EVIDENCE_TOOLTIP,
  parseEvidenceTimestamps,
  resolveFindingEvidence,
  resolveTimestampEvidence,
} from '../src/utils/evidenceNav.js'

describe('evidenceNav', () => {
  it('exports glyph and Scope-preserving tooltip', () => {
    assert.equal(EVIDENCE_GLYPH, '\u2197')
    assert.match(EVIDENCE_TOOLTIP, /Scope or Filters/)
  })

  it('only jump: links are timestamps', () => {
    assert.deepEqual(parseEvidenceTimestamps('jump:2000, Jump:7.5', '', null, 'again jump:2000'), [2000, 7])
    // Durations, counts and rates; "132 slice" and "32 sync" once read as seconds.
    for (const text of ['NC[66] (Max 30.741 ms)', '132 slice deadline violation(s)',
      '32 sync object(s)', 'Rate=3132.19/s', 'count 42 gaps', '1234567 segments']) {
      assert.deepEqual(parseEvidenceTimestamps(text), [], text)
    }
  })

  // The same case as tests/test_evidence_nav.py.
  it('a quoted duration leads to its slice or gap', () => {
    const ev = (kind, task, start, duration, jump) => ({
      kind, task, mk: `mk ${task}`, start, stop: start + duration, duration, jump_ns: jump,
    })
    const events = [ev('exec', 'A[1]', 1000, 20, 1000), ev('exec', 'A[1]', 5000, 90, 5000),
      ev('block', 'A[1]', 7000, 300, 7300), ev('inter', 'A[1]', 1000, 4000, 5000),
      ev('exec', 'B[2]', 9000, 500, 9000)]
    const resolve = (id, title, text) => resolveFindingEvidence(
      { id, title, text, evidence_text: text }, events, 0, 10_000)

    let out = resolve('exec_max', 'Largest execution-time maxima', 'A[1] (Max 90.000 ms), B[2] (Max 80 ms)')
    assert.deepEqual([out.ns, out.task, out.mk, out.note, out.multi],
      [5000, 'A[1]', 'mk A[1]', 'Longest slice of A[1]', false])
    out = resolve('blocking', 'Off-CPU', 'A[1] (n=1, Max 300 ms)')
    assert.deepEqual([out.ns, out.note], [7300, 'Longest off-CPU gap of A[1]'])
    // Its own time wins; a finding about a task goes to one of its episodes.
    assert.equal(resolve('exec_max', '', 'A[1] at jump:1000').ns, 1000)
    out = resolve('top_cpu', 'Highest CPU consumers', 'A[1] (13.8%)')
    assert.ok(out.ns >= 1000 && out.ns <= 5000, out.ns)
    // About the whole range: no moment to invent.
    for (const [id, text] of [['load_balance_ok', 'Load Balance Score 93% (σ=9.7%, G=0.068)'],
      ['deadlines', '132 slice deadline violation(s)'],
      ['sync_bounce', '32 sync object(s) with Core bounce > 0']]) {
      out = resolve(id, '', text)
      assert.equal(out.ok, false, id)
      assert.match(out.reason, /No locatable/)
    }
  })

  it('resolveFindingEvidence prefers latest evidence time', () => {
    const out = resolveFindingEvidence(
      {
        title: 'Tail',
        task: 'Worker[3]',
        evidence: [{ time: 1000 }, { time: 5000 }],
      },
      [],
      0,
      10_000,
    )
    assert.equal(out.ok, true)
    assert.equal(out.ns, 5000)
    assert.equal(out.multi, true)
    assert.equal(out.task, 'Worker[3]')
  })

  it('resolveFindingEvidence fails when nothing locatable', () => {
    const out = resolveFindingEvidence({ title: 'x' }, [], 0, 0)
    assert.equal(out.ok, false)
    assert.match(out.reason, /No locatable/)
  })

  it('resolveTimestampEvidence clamps and validates', () => {
    const ok = resolveTimestampEvidence(50, { task: 'T', timeMin: 100, timeMax: 200 })
    assert.equal(ok.ok, true)
    assert.equal(ok.ns, 100)
    const bad = resolveTimestampEvidence(null)
    assert.equal(bad.ok, false)
  })
})
