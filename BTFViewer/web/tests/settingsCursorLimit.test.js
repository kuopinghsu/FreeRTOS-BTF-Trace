/** The cursor limit of the Settings dialog: a lower one removes cursors with
 *  Save only, and Undo brings them back. The functions of App.vue, with
 *  stand-ins for what they use. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { ref } from 'vue'

import { useTraceTabs } from '../src/composables/useTraceTabs.js'
import { InteractionHandler } from '../src/renderer/InteractionHandler.js'
import {
  normalizeSettings, resizeTabCursors, settingsForDraft, settingsWhileTyping,
} from '../src/utils/settingsStore.js'
import { getPlacedCursors } from '../src/utils/statsRange.js'
import { createUndoStack } from '../src/utils/undoStack.js'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')

function settingsApp() {
  const tabs = useTraceTabs()
  const scope = {
    ...tabs, resizeTabCursors, normalizeSettings, getPlacedCursors, createUndoStack,
    applySettingsToRuntime: normalizeSettings,
    appSettings: normalizeSettings({ maxCursors: 8 }),
    eclipsePanels: {},
    settingsOpen: ref(true),
    mergeSectionCollapsed: v => v,
    settingsRevertSnapshot: normalizeSettings({ maxCursors: 8 }),
  }
  for (const name of [
    'setColorblindMode', 'syncTimelineOptionsFromSettings', 'saveSettings', 'scheduleRender',
    'autofitCpuLoadPaneHeight', 'showToast', 'scheduleSessionSave',
  ]) scope[name] = () => {}
  const names = [
    'applyAppSettings', 'onSettingsPreview', 'closeSettingsDialog', 'onSettingsSave', 'tabUndoStack',
    'onUndo', 'applyUndoSnapshot',
  ]
  const code = names.map(name => new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(app)[0]).join('\n')
  return { ...scope, ...new Function(...Object.keys(scope), `${code}\nreturn { ${names.join(', ')} }`)(...Object.values(scope)) }
}

const SIX = [10, 20, 30, 40, 50, 60, null, null]

describe('a lower cursor limit in Settings', () => {
  function open() {
    const t = settingsApp()
    t.openTab('a.btf')
    t.openTab('b.btf')
    for (const tab of t.tabs.value) tab.cursors = [...SIX]
    return t
  }

  it('leaves the cursors alone until Save', () => {
    const t = open()
    const draft = { ...t.appSettings, maxCursors: 4, darkMode: !t.appSettings.darkMode }
    t.onSettingsPreview(settingsWhileTyping(draft, t.appSettings))
    assert.equal(t.appSettings.darkMode, draft.darkMode)
    // What comes back from the preview leaves the new limit in the form.
    Object.assign(draft, settingsForDraft(draft, t.appSettings))
    assert.equal(draft.maxCursors, 4)
    assert.deepEqual(t.tabs.value.map(tab => tab.cursors), [SIX, SIX])
    t.closeSettingsDialog()
    assert.equal(t.appSettings.maxCursors, 8)
    assert.deepEqual(t.tabs.value.map(tab => tab.cursors), [SIX, SIX])
  })

  it('removes the oldest with Save, and Undo brings them back in every tab', () => {
    const t = open()
    t.onSettingsSave(normalizeSettings({ ...t.appSettings, maxCursors: 4 }))
    assert.deepEqual(t.tabs.value.map(tab => tab.cursors), [[30, 40, 50, 60], [30, 40, 50, 60]])
    for (const tab of t.tabs.value) {
      t.activeTabId.value = tab.id
      t.onUndo()
      assert.deepEqual(tab.cursors, SIX)
    }
    // The next cursor takes the place of the oldest ones.
    const handler = { _opts: { getMaxCursors: () => 4 } }
    InteractionHandler.prototype.setCursors.call(handler, SIX)
    InteractionHandler.prototype._assignCursorSlot.call(handler, 70)
    assert.deepEqual(handler._cursors, [40, 50, 60, 70])
  })

  it('adds no undo step when nothing is removed', () => {
    const t = open()
    t.onSettingsSave(normalizeSettings({ ...t.appSettings, maxCursors: 6 }))
    assert.deepEqual(t.cursors.value, [10, 20, 30, 40, 50, 60])
    assert.equal(t.tabUndoStack().canUndo(), false)
  })
})
