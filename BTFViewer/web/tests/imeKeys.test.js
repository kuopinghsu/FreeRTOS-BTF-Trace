import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { isImeKey, unlessIme } from '../src/utils/imeKeys.js'

const key = (e) => ({ prevented: 0, preventDefault() { this.prevented++ }, isComposing: false, keyCode: 13, ...e })

describe('keys of an input method', () => {
  it('knows the Enter that accepts a candidate, also the one of Safari', () => {
    assert.equal(isImeKey(key({ isComposing: true })), true)
    assert.equal(isImeKey(key({ keyCode: 229 })), true)
    assert.equal(isImeKey(key()), false)
  })

  it('keeps them from the command of a text field', () => {
    let ran = 0
    const enter = unlessIme((...args) => { ran++; assert.deepEqual(args, []) })
    const ime = key({ isComposing: true })
    enter(ime)
    assert.deepEqual([ran, ime.prevented], [0, 0])
    const plain = key()
    enter(plain)
    assert.deepEqual([ran, plain.prevented], [1, 1])
  })

  it('is asked by every field for words', () => {
    const src = f => readFileSync(new URL(`../src/components/${f}.vue`, import.meta.url), 'utf8')
    assert.match(src('SnapshotEditor'), /@keydown\.enter\.exact="onTextEnter"/)
    assert.match(src('SnapshotEditor'), /if \(isImeKey\(e\)\) return\n\s*if \(e\.key === 'Escape'\)/)
    assert.match(src('AiAssistantPanel'), /@keydown\.enter\.exact\.prevent="onDraftEnter"/)
    assert.match(src('InvestigationNotebookDialog'), /@keydown\.enter="onDraftEnter"/)
    assert.match(src('InvestigationNotebookDialog'), /@keydown\.enter="onExplanationEnter"/)
  })
})
