import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  finishedNumbers, normalizeSettings, settingsWhileTyping, unfinishedNumbers,
} from '../src/utils/settingsStore.js'

/** What the fields of the Settings dialog do while a number is typed: each
 * key changes the draft, and what comes back from the preview goes into it. */
function typed(key, keys, shown = normalizeSettings(null)) {
  const draft = { ...shown }
  const seen = []
  let text = ''
  for (const k of keys) {
    text += k
    draft[key] = text === '' ? '' : Number(text)
    shown = settingsWhileTyping(draft, shown)
    const back = normalizeSettings(shown)
    for (const x of unfinishedNumbers(draft)) delete back[x]
    Object.assign(draft, back)
    assert.equal(draft[key], Number(text), `"${text}" is still in the field`)
    seen.push(shown[key])
  }
  Object.assign(draft, finishedNumbers(draft, shown))
  return { seen, end: draft[key] }
}

describe('typing a number in Settings', () => {
  it('leaves the digits alone and counts once they are in the range', () => {
    assert.deepEqual(typed('uiFontSize', '16'), { seen: [12, 16], end: 16 })
    assert.deepEqual(typed('labelWidth', '200'), { seen: [normalizeSettings(null).labelWidth, normalizeSettings(null).labelWidth, 200], end: 200 })
    assert.deepEqual(typed('cpuBudgetPct', '75'), { seen: [7, 75], end: 75 })
  })

  it('takes the nearest number allowed once typing is done', () => {
    assert.equal(typed('uiFontSize', '99').end, 18)
    assert.equal(typed('uiFontSize', '1').end, 8)
  })

  it('brings the last number back into an emptied field', () => {
    const shown = { ...normalizeSettings(null), uiFontSize: 14 }
    const draft = { ...shown, uiFontSize: '' }
    assert.deepEqual(unfinishedNumbers(draft), ['uiFontSize'])
    assert.equal(settingsWhileTyping(draft, shown).uiFontSize, 14)
    assert.deepEqual(finishedNumbers(draft, shown), { uiFontSize: 14 })
  })
})
