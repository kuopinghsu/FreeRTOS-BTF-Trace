// Desktop ↔ web parity guards from the full source-tree review. Expected
// values were taken from the desktop app (btf_viewer_pkg) — keep in lockstep
// with tests/test_source_tree_parity.py.
import test from 'node:test'
import assert from 'node:assert/strict'

import { stiNoteColor, taskColor } from '../src/utils/colors.js'
import { formatLoadingPct } from '../src/utils/loadingState.js'
import { roundHalfEven } from '../src/utils/numericFormat.js'

test('STI note colours match desktop _sti_color (crc32 % 16 palette)', () => {
  // Desktop: my_custom_note #6bcb77, alpha #a8dadc, beta #ffd93d.
  assert.equal(stiNoteColor('my_custom_note').toLowerCase(), '#6bcb77')
  assert.equal(stiNoteColor('alpha').toLowerCase(), '#a8dadc')
  assert.equal(stiNoteColor('beta').toLowerCase(), '#ffd93d')
})

test('IDLE greys use task id first, then the suffix, as desktop _task_color', () => {
  const greys = [180, 160, 140, 120, 100, 80]
  for (const [name, idx] of [['IDLE0', 0], ['IDLE1', 1], ['IDLE7', 7], ['[0/3]IDLE1', 3]]) {
    const v = greys[idx % greys.length]
    assert.equal(taskColor(name, name), `rgb(${v},${v},${v})`, name)
  }
})

test('loading percent rounds half to even like Python round()', () => {
  // Desktop format_loading_pct: 12.5→10, 37.5→40, 62.5→60, 3→5.
  assert.deepEqual([12.5, 37.5, 62.5, 3].map(formatLoadingPct), ['10', '40', '60', '5'])
})

test('roundHalfEven matches Python round() on ties', () => {
  assert.deepEqual([0.5, 1.5, 2.5, -0.5, -1.5, 3.4, 3.6].map(roundHalfEven),
    [0, 2, 2, 0, -2, 3, 4])
})

// ---- "Match desktop" follow-up: cursor model, Jump to Time, time text ----
import { compactCursorSlots, removeCursorSlot } from '../src/utils/cursorSlots.js'
import { parseJumpTime, parseTimeInput, JUMP_TIME_ERROR } from '../src/utils/jumpTime.js'
import { formatTime } from '../src/utils/timeFormat.js'

test('removing a cursor closes the gap and renumbers (desktop list model)', () => {
  assert.deepEqual(removeCursorSlot([10, 20, 30, null], 0), [20, 30, null, null])
  assert.deepEqual(removeCursorSlot([10, 20, 30, null], 1), [10, 30, null, null])
  assert.deepEqual(compactCursorSlots([null, 5, null, 7], 4), [5, 7, null, null])
  assert.deepEqual(compactCursorSlots([1, 2, 3], 2), [1, 2])
})

test('Jump to Time parses like desktop _parse_time_input (bare number = ns)', () => {
  const cases = {
    1234: 1234, '1.5 us': 1500, '200ns': 200, '2.5 ms': 2500000, '0.001 s': 1000000,
    '1e3': 1000, '5u': 5000, '3m': 3000000, '2 µs': 2000, '+3us': 3000,
    '2.5': 2, '1.5': 2, '0.5': 0, abc: null, '2 sec': null,
  }
  for (const [text, want] of Object.entries(cases)) assert.equal(parseTimeInput(text), want, text)
  assert.equal(JUMP_TIME_ERROR, 'Unrecognised format. Try: 1.5 us, 200 ns, 1500000')
  // Both characters for micro.
  for (const text of ['1.5 \u00b5s', '1.5 \u03bcs', '1.5\u03bc']) assert.equal(parseTimeInput(text), 1500, text)
})

test('Jump to Time goes to the typed time in the unit of the trace', () => {
  for (const [text, scale, want] of [
    ['1.5 s', 'us', 1_500_000], ['1.5 s', 'ns', 1_500_000_000],
    ['2 ms', 'ms', 2], ['1.5 ns', 'ps', 1500], ['1500000', 'us', 1_500_000],
    ['1e3', 'us', 1000], ['-4 us', 'us', -4], ['1.5 \u03bcs', 'ns', 1500], ['abc', 'us', null],
    ['', 'us', null], ['1e999', 'us', null], ['1e305 s', 'ns', null],
  ]) {
    assert.equal(parseJumpTime(text, scale), want, `${text} in ${scale}`)
  }
})

test('formatTime pads whole base-unit values like desktop _format_time', () => {
  assert.equal(formatTime(480, 'us'), '480.000 µs')
  assert.equal(formatTime(42, 'ns'), '42.000 ns')
  assert.equal(formatTime(0.5, 'us'), '500.000 ns')
  assert.equal(formatTime(1062500, 'ns'), '1.063 ms')
})
