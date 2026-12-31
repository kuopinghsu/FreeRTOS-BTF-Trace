import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
const from = app.indexOf('function onGlobalKeydown(e) {')
const keys = app.slice(from, app.indexOf('\n}\n', from))

describe('Focus Mode: Escape', () => {
  it('closes an open dialog first', () => {
    const focus = keys.indexOf('setFocusMode(false)')
    assert.ok(focus > 0)
    for (const close of ['jumpDialogOpen.value = false', 'onSettingsCancel()', 'helpOpen.value = false',
      'aboutOpen.value = false', 'analysisOpen.value = false', 'onSnapshotEditorClose()',
      'compareOpen.value = false']) {
      const at = keys.indexOf(close)
      assert.ok(at > 0 && at < focus, `${close} must come before Focus Mode ends`)
    }
  })
})

describe('Jump to Time: Escape', () => {
  it('closes it from its field, which has the focus, before the typing guard', () => {
    const rule = keys.indexOf('jumpDialogOpen.value = false')
    assert.ok(rule > 0 && rule < keys.indexOf('if (isTypingTarget(e.target)) return'))
  })
})

describe('Dialogs with menus: Escape', () => {
  it('leaves the dialog open when a menu in it took the key', () => {
    const rule = keys.indexOf('if (e.defaultPrevented) return')
    assert.ok(rule > 0 && rule < keys.indexOf('analysisOpen.value = false'))
    assert.ok(rule < keys.indexOf('onSettingsCancel()'))
  })

  it('closes the model list of Settings wherever the focus is', () => {
    const settings = readFileSync(new URL('../src/components/SettingsDialog.vue', import.meta.url), 'utf8')
    const code = ['bindAiModelMenuChrome', 'closeAiModelMenuOnEscape']
      .map(name => new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(settings)[0]).join('\n')
    const on = new Map()
    const target = {
      addEventListener: (type, fn) => on.set(type, fn),
      removeEventListener: (type, fn) => { if (on.get(type) === fn) on.delete(type) },
    }
    const open = { value: true }
    const bind = new Function('document', 'window', 'aiModelMenuOpen', 'nextTick', 'placeAiModelMenu',
      `let aiModelMenuCloser = null\n${code}\nreturn bindAiModelMenuChrome`)(target, target, open, () => {}, () => {})
    bind(true)
    let taken = false
    on.get('keydown')({ key: 'Escape', preventDefault: () => { taken = true } })
    assert.deepEqual([open.value, taken], [false, true])
    bind(false)
    assert.equal(on.size, 0)
  })
})

describe('Statistics plot: Escape', () => {
  it('has the focus while it is open, and gives it back', () => {
    const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')
    const code = /^watch\(plotDialogEl, [\s\S]*?^\}\)$/m.exec(panel)[0]
    const element = () => ({ isConnected: true, focus() { doc.activeElement = this } })
    const doc = { body: {} }
    const row = element()
    const dialog = element()
    doc.activeElement = row
    let opened, cleanup
    new Function('watch', 'plotDialogEl', 'document', 'ResizeObserver', code)(
      (_, fn) => { opened = fn }, { value: dialog }, doc, class { observe() {} disconnect() {} })
    opened(dialog, null, (fn) => { cleanup = fn })
    assert.equal(doc.activeElement, dialog)
    doc.activeElement = doc.body
    cleanup()
    assert.equal(doc.activeElement, row)
  })
})

describe('Migration & Corridor Inspector: Escape', () => {
  it('closes it from its task filter too, before the typing guard', () => {
    const rule = keys.indexOf("e.target?.closest?.('.ci-dialog')")
    const guard = keys.indexOf('if (isTypingTarget(e.target)) return')
    assert.ok(rule > 0 && guard > 0)
    assert.ok(rule < guard, 'fields in the Inspector must not swallow Escape')
  })

  it('leaves it open when an open list took the key', () => {
    assert.match(keys, /if \(!e\.defaultPrevented\) onInspectorClose\(\)/)
  })
})
