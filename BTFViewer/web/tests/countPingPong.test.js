import { describe, it } from 'node:test'
import assert from 'node:assert/strict'

import { countPingPong } from '../src/utils/migrationAnalysis.js'

// The same cases as tests/test_core_migrations_ping.py.
const CASES = [
  ['there and back', [[300, 0, 1], [600, 1, 0]], 1],
  ['back and forth', [[300, 0, 1], [600, 1, 0], [900, 0, 1]], 2],
  ['a loop through three cores', [[300, 0, 1], [600, 1, 2], [900, 2, 0]], 0],
  ['a bounce inside a longer way', [[100, 0, 1], [200, 1, 2], [300, 2, 1], [400, 1, 0]], 1],
  ['just inside the window', [[0, 0, 1], [1000, 1, 0]], 1],
  ['just outside the window', [[0, 0, 1], [1001, 1, 0]], 0],
  ['one way only', [[300, 0, 1]], 0],
  ['no migration', [], 0],
]

describe('Core Migrations: Ping', () => {
  for (const [name, hops, want] of CASES) {
    it(`counts ${want} for ${name}`, () => {
      const migs = hops.map(([ns, a, b]) => ({ ns, fromCore: `Core_${a}`, toCore: `Core_${b}` }))
      assert.equal(countPingPong(migs), want)
    })
  }

  it('counts 0 without a list', () => {
    assert.equal(countPingPong(undefined), 0)
  })
})
