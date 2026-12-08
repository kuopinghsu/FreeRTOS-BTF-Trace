import assert from 'node:assert/strict'
import { test } from 'node:test'

import { cpuLoadGridLabels } from '../src/utils/cpuLoadHelpers.js'

test('CPU load grid labels preserve the default and tall-row tick sets', () => {
  assert.deepEqual(cpuLoadGridLabels(30, 12).map(({ pct }) => pct), [0, 50])
  assert.deepEqual(cpuLoadGridLabels(120, 18).map(({ pct }) => pct), [0, 25, 50, 75])
})

test('CPU load grid drops a label if it would clip the SVG edge', () => {
  assert.deepEqual(cpuLoadGridLabels(16, 18), [])
  assert.deepEqual(cpuLoadGridLabels(30, 18).map(({ pct }) => pct), [25])
  assert.deepEqual(cpuLoadGridLabels(48, 18).map(({ pct }) => pct), [0, 50])
})
