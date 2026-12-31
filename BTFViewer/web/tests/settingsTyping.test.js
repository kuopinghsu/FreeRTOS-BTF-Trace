import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  finishedNumbers, normalizeSettings, settingsForDraft, settingsWhileTyping, unfinishedNumbers,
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
    Object.assign(draft, settingsForDraft(draft, shown))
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

describe('typing a text in the AI settings', () => {
  const withField = (settings, field, value) => ({
    ...settings, aiPresets: { ...settings.aiPresets, ollama: { ...settings.aiPresets.ollama, [field]: value } },
  })

  it('keeps the slashes of a Base URL and the spaces of a model', () => {
    for (const [field, whole] of [['baseUrl', 'http://myhost:8000/v1'], ['model', 'my model']]) {
      let shown = normalizeSettings(null)
      let draft = { ...shown }
      let text = ''
      for (const k of whole) {
        text += k
        draft = withField(draft, field, text)
        shown = settingsWhileTyping(draft, shown)
        Object.assign(draft, settingsForDraft(draft, shown))
        assert.equal(draft.aiPresets.ollama[field], text)
      }
      assert.equal(shown.aiPresets.ollama[field], whole)
    }
  })

  it('still takes settings that changed elsewhere', () => {
    const draft = withField(normalizeSettings(null), 'baseUrl', 'http://a/')
    const other = { ...withField(normalizeSettings(null), 'baseUrl', 'http://b'), darkMode: !draft.darkMode }
    assert.deepEqual(Object.keys(settingsForDraft(draft, other)).sort(), ['aiPresets', 'darkMode'])
    Object.assign(draft, settingsForDraft(draft, other))
    assert.equal(draft.aiPresets.ollama.baseUrl, 'http://b')
  })
})
