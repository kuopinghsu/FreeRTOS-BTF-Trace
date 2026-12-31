import test from 'node:test'
import assert from 'node:assert/strict'
import { buildComparisonEvidence, describeCoreDistribution, formatEvidenceCell } from '../src/utils/compareEvidence.js'
const task = (values = {}) => ({ cpu: 0, runs: 0, cores: ['Core_0'], primary: 'Core_0', migrations: 0, execution: 0, blocking: 0, response: 0, ...values })
test('focused evidence preserves presence, zero baselines, migration signs and concentration', () => {
  const a = { same: task({ migrations: 2, execution: 10 }), missing: task({ migrations: 6 }) }
  const b = { same: task({ migrations: 4, execution: 20 }), added: task({ response: 100 }) }
  const out = buildComparisonEvidence(a, b, [['Task count', 2, 2]])
  assert.deepEqual(out.task_presence.map(r => [r[0], r[1], r[2], r[7]]), [['added', false, true, 'New in Candidate'], ['missing', true, false, 'Missing in Candidate']])
  const same = out.migration_concentration.find(r => r[0] === 'same')
  assert.deepEqual(same.slice(1), [2, 4, 25, 100, 75])
  assert.equal(out.timing_change_candidates.find(r => r[0] === 'same')[4], -2)
  assert.equal(out.relative_changes.find(r => r[0] === 'Response P99 / added')[4], null)
  assert.equal(formatEvidenceCell('relative_changes', null, 4), 'new')
  assert.equal(formatEvidenceCell('relative_changes', 0, 4), '0.0')
  assert.equal(out.relative_changes.find(r => r[0] === 'Execution Max / same')[4], 100)
})
// The same cases as tests/test_compare_evidence.py.
test('numbers have the digits of the desktop', () => {
  for (const [value, text] of [
    [1234567, '1234567'], [-297346000, '-297346000'], [1234567.25, '1234567.25'],
    [46876.123456, '46876.123'], [12.5, '12.5'], [66.66666666666667, '66.6667'],
    [0.000125, '0.000125'], [0, '0'], [null, '\u2014'],
  ]) assert.equal(formatEvidenceCell('timing_change_candidates', value, 1), text)
  assert.equal(formatEvidenceCell('relative_changes', 12.345, 4), '12.3')
  assert.equal(formatEvidenceCell('relative_changes', 12.25, 4), '12.2')
  assert.equal(formatEvidenceCell('timing_change_candidates', 1000.0625, 1), '1000.062')
})
test('core distribution compares actual sets and primary identity', () => {
  assert.equal(describeCoreDistribution(task(), task()), 'Stable')
  assert.equal(describeCoreDistribution(task(), task({ cores: ['Core_1'] })), 'Core set changed')
  assert.equal(describeCoreDistribution(task(), task({ cores: ['Core_0', 'Core_1'] })), 'Expanded')
  assert.equal(describeCoreDistribution(task({ cores: ['Core_0', 'Core_1'] }), task()), 'Reduced')
  assert.equal(describeCoreDistribution(task({ primary: 'Core_1' }), task()), 'Primary changed')
})
