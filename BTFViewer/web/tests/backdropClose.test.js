import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { vBackdropClose } from '../src/utils/backdropClose.js'

/** A backdrop with a dialog in it. `press` and `click` name where the event starts. */
function backdrop(close) {
  const on = {}
  const el = { addEventListener: (type, fn) => { on[type] = fn } }
  const dialog = {}
  vBackdropClose.beforeMount(el, { value: close })
  return { el, dialog, press: target => on.mousedown({ target }), click: target => on.click({ target }) }
}

describe('closing a dialog by its backdrop', () => {
  it('takes a click on the backdrop', () => {
    let closed = 0
    const b = backdrop(() => { closed++ })
    b.press(b.el)
    b.click(b.el)
    assert.equal(closed, 1)
  })

  it('leaves the dialog open when a drag that began in it ends on the backdrop', () => {
    let closed = 0
    const b = backdrop(() => { closed++ })
    b.press(b.dialog)
    b.click(b.el)
    assert.equal(closed, 0)
    // Nor does an earlier press count for it, whose click never came.
    b.press(b.el)
    b.press(b.dialog)
    b.click(b.el)
    assert.equal(closed, 0)
    b.press(b.dialog)
    b.click(b.dialog)
    assert.equal(closed, 0)
  })

  it('calls the handler of the latest render', () => {
    const calls = []
    const b = backdrop(() => calls.push('old'))
    vBackdropClose.beforeUpdate(b.el, { value: () => calls.push('new') })
    b.press(b.el)
    b.click(b.el)
    assert.deepEqual(calls, ['new'])
  })

  it('is what the dialogs with text to select use', () => {
    const src = f => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8')
    const files = ['App.vue', ...readdirSync(new URL('../src/components', import.meta.url))
      .filter(f => /Dialog\.vue$/.test(f)).map(f => `components/${f}`),
    'components/StatsReferenceViewer.vue', 'components/StatisticsPanel.vue', 'components/TagFormatControl.vue']
    for (const f of files) assert.doesNotMatch(src(f), /@click\.self/, f)
    assert.match(src('components/SettingsDialog.vue'), /v-backdrop-close="onOverlayBackdropClick"/)
  })
})
