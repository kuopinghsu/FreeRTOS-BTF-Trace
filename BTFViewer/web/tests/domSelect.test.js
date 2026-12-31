import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

import {
  domSelectValueEqual,
  fitMenuPosition,
  normalizeDomSelectOptions,
  placeDomSelectList,
} from '../src/utils/domSelect.js'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')

describe('domSelect', () => {
  it('normalizes string and object options', () => {
    assert.deepEqual(normalizeDomSelectOptions(['English', '日本語']), [
      { value: 'English', label: 'English', disabled: false, title: '' },
      { value: '日本語', label: '日本語', disabled: false, title: '' },
    ])
    assert.deepEqual(normalizeDomSelectOptions([
      { value: true, label: 'Dark' },
      { value: 'fit', label: 'Fit', title: 'Fit view' },
    ]), [
      { value: true, label: 'Dark', disabled: false, title: '' },
      { value: 'fit', label: 'Fit', disabled: false, title: 'Fit view' },
    ])
  })

  it('compares values with strict equality', () => {
    assert.equal(domSelectValueEqual(10, 10), true)
    assert.equal(domSelectValueEqual('10', 10), false)
    assert.equal(domSelectValueEqual(true, true), true)
  })

  it('places a fixed listbox under the trigger by default', () => {
    const style = placeDomSelectList({ left: 40, top: 20, width: 160, bottom: 44 })
    assert.equal(style.position, 'fixed')
    assert.ok(Number(style.top.replace('px', '')) >= 44)
    assert.equal(style.zIndex, '12050')
    assert.match(style.left, /^40px$/)
    assert.equal(style.minWidth, '160px')
    assert.equal(style.width, 'max-content')
  })

  it('moves a list wider than its trigger left to keep it inside the window', () => {
    const place = (left, listWidth) => placeDomSelectList(
      { left, top: 20, width: 120, bottom: 44 }, { viewportWidth: 1280, viewportHeight: 800, listWidth })
    assert.equal(place(1150, 100).left, '1150px')
    assert.equal(place(1150, 400).left, '872px')
    assert.equal(place(100, 400).left, '100px')
    assert.equal(place(1150, 1264).left, '8px')
    assert.equal(place(1150, 400).maxWidth, '1264px')
    const sel = readFileSync(join(root, 'src/components/DomSelect.vue'), 'utf8')
    assert.match(sel, /listWidth: listEl\.value\?\.offsetWidth/)
  })

  it('keeps a context menu inside the window', () => {
    const at = (x, y) => fitMenuPosition(x, y, { width: 180, height: 300, viewportWidth: 1000, viewportHeight: 700 })
    assert.deepEqual(at(100, 50), { x: 100, y: 50 })
    assert.deepEqual(at(990, 690), { x: 812, y: 392 })
    assert.deepEqual(fitMenuPosition(50, 50, { width: 180, height: 300, viewportWidth: 150, viewportHeight: 200 }), { x: 8, y: 8 })
    const ai = readFileSync(join(root, 'src/components/AiAssistantPanel.vue'), 'utf8')
    assert.match(ai, /Object\.assign\(logMenu, fitMenuPosition\(ev\.clientX, ev\.clientY/)
  })

  it('takes Escape while the list is open, before the dialog around it', () => {
    const sel = readFileSync(join(root, 'src/components/DomSelect.vue'), 'utf8')
    assert.match(sel, /doc\.addEventListener\('keydown', closeOnEscape, true\)/)
    assert.match(sel, /removeEventListener\('keydown', closeOnEscape, true\)/)
    assert.match(sel, /function closeOnEscape\(ev\) \{[^}]*ev\.stopPropagation\(\)\s*open\.value = false/)
  })

  it('wires DomSelect into AI panel and documents tab-capture gap', () => {
    const ai = readFileSync(join(root, 'src/components/AiAssistantPanel.vue'), 'utf8')
    const rec = readFileSync(join(root, 'src/utils/demoRecorder.js'), 'utf8')
    assert.match(ai, /DomSelect/)
    assert.doesNotMatch(ai, /<select/)
    assert.ok(rec.includes('DomSelect.vue'))
    assert.ok(rec.includes('<select>'))
  })
})
