/** What "All tasks" does to cursors and view, and the panel width a session
 *  keeps: the functions of App.vue with real tabs. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { nextTick, reactive, ref } from 'vue'

import { useTraceTabs } from '../src/composables/useTraceTabs.js'
import { resizeTabCursors } from '../src/utils/settingsStore.js'
import { createUndoStack } from '../src/utils/undoStack.js'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')

function load(names, scope) {
  const code = names.map((name) => {
    const found = new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(app)
    assert.ok(found, name)
    return found[0]
  }).join('\n')
  return new Function(...Object.keys(scope), `${code}\nreturn { ${names.join(', ')} }`)(...Object.values(scope))
}

function filterApp() {
  const tabs = useTraceTabs()
  const { activeTab, activeTabId } = tabs
  const view = { timeStart: 0, timeEnd: 1000 }
  const nothing = () => {}
  const scope = {
    ...tabs, nextTick, createUndoStack, resizeTabCursors,
    appSettings: { maxCursors: 4 },
    timelineOptions: reactive({ viewMode: 'task', taskFilterKeys: null, heatmapFilterLabel: null, layoutRev: 0 }),
    timelinePanelRef: ref({
      getViewport: () => ({ ...view }),
      applyViewport: vp => Object.assign(view, { timeStart: vp.timeStart, timeEnd: vp.timeEnd }),
      zoomToTimeRange: (lo, hi) => Object.assign(view, { timeStart: lo, timeEnd: hi }),
      expandCoresForMergeKeys: nothing,
      clearAllCursorsViaHandler: () => { activeTab.value.cursors = [null, null, null, null] },
    }),
    statsPaused: ref(false),
    inspectorOpen: ref(false), inspectorMode: ref(''), inspectorFocusPair: ref(null),
    requestAnimationFrame: f => f(),
  }
  for (const name of [
    'showToast', 'scheduleRender', 'autofitCpuLoadPaneHeight', 'scheduleSessionSave', 'onStatsScopeChange',
    'highlightForJump', 'openStatsSection',
  ]) scope[name] = nothing
  const fns = load([
    'saveFiltersToActiveTab', 'syncFiltersFromTab', 'syncTimelineViewport', 'tabUndoStack', 'pushUndoSnapshot',
    'applyUndoSnapshot', 'onUndo', 'setRangeCursors', 'clearCursors', 'onMigratedFilterChange',
    '_captureInspectorRestoreSnapshot', 'openInspector', 'onOpenHeatmap', 'onOpenPairHeatmap', 'onOpenPairChord',
    'onInspectorClose', 'clearHeatmapTaskFilter', 'onCorridorSpotlight', 'onStatsFilterTimeline',
  ], scope)
  tabs.openTab('a.btf')
  return {
    ...scope, ...fns, view,
    placed: () => activeTab.value.cursors.filter(c => c != null),
    put(...times) {
      activeTab.value.cursors = [...times, ...Array(4 - times.length).fill(null)]
      return times
    },
    async spotlight() {
      fns.onCorridorSpotlight({ mergeKeys: ['A', 'B'], pairLabel: 'x', binLo: 500, binHi: 600 })
      await nextTick()
    },
    async allTasks() {
      fns.clearHeatmapTaskFilter()
      await nextTick()
      assert.equal(scope.timelineOptions.taskFilterKeys, null)
      assert.equal(scope.statsPaused.value, false)
    },
    front(id) {
      fns.saveFiltersToActiveTab()
      activeTabId.value = id
      fns.syncFiltersFromTab(activeTab.value)
      fns.onInspectorClose()
    },
  }
}

describe('All tasks', () => {
  it('restores the view of its own tab', async () => {
    const t = filterApp()
    const a = t.activeTabId.value
    const own = t.put(100, 200, 330)
    t.onOpenHeatmap()
    await t.spotlight()
    assert.deepEqual(t.placed(), [500, 600])

    t.openTab('b.btf')
    const b = t.activeTabId.value
    t.front(b)
    const other = t.put(750)
    t.onOpenHeatmap()
    t.onInspectorClose()
    t.front(a)
    assert.ok(t.timelineOptions.taskFilterKeys)
    await t.allTasks()
    assert.deepEqual(t.placed(), own)
    assert.deepEqual([t.view.timeStart, t.view.timeEnd], [0, 1000])
    t.front(b)
    assert.deepEqual(t.placed(), other)
  })

  it('restores the view from before the filter', async () => {
    const t = filterApp()
    const own = t.put(100, 200, 330)
    for (const open of [t.onOpenHeatmap, t.onOpenPairHeatmap, t.onOpenPairChord]) {
      open({ fromCore: 'Core_0', toCore: 'Core_1' })
      await t.spotlight()
      // Opened again with the filter on.
      t.onInspectorClose()
      open({ fromCore: 'Core_0', toCore: 'Core_1' })
      await t.allTasks()
      assert.deepEqual(t.placed(), own)
      // Filtered again in the same window.
      await t.spotlight()
      await t.allTasks()
      assert.deepEqual(t.placed(), own)
      assert.equal(t.view.timeEnd, 1000)
      t.onInspectorClose()
    }
  })

  it('keeps the cursors when the filter came from Statistics', async () => {
    const t = filterApp()
    let own = t.put(100, 200, 330)
    t.onStatsFilterTimeline({ mergeKeys: ['A'], pairLabel: 'A' })
    await t.allTasks()
    assert.deepEqual(t.placed(), own)

    // The Inspector was open before: its view is not the one to go back to.
    t.onOpenHeatmap()
    t.onInspectorClose()
    own = t.put(400, 600)
    t.onStatsFilterTimeline({ mergeKeys: ['A'], pairLabel: 'A' })
    await t.allTasks()
    assert.deepEqual(t.placed(), own)

    // The Inspector on top of such a filter does move the view.
    t.onStatsFilterTimeline({ mergeKeys: ['A'], pairLabel: 'A' })
    t.onOpenHeatmap()
    await t.spotlight()
    assert.deepEqual(t.placed(), [500, 600])
    await t.allTasks()
    assert.deepEqual(t.placed(), own)
  })

  it('can be undone when it replaces cursors', async () => {
    const t = filterApp()
    t.put(100, 200)
    t.onOpenHeatmap()
    await t.spotlight()
    const own = t.put(700, 800, 900)
    await t.allTasks()
    assert.deepEqual(t.placed(), [100, 200])
    t.onUndo()
    assert.deepEqual(t.placed(), own)
  })

  it('gives back as many cursors as Settings allow now', async () => {
    const t = filterApp()
    t.put(100, 200)
    t.onOpenHeatmap()
    await t.spotlight()
    t.appSettings.maxCursors = 6
    await t.allTasks()
    assert.deepEqual(t.activeTab.value.cursors, [100, 200, null, null, null, null])
  })

  it('is not what Migrated only does to the cursors', () => {
    const t = filterApp()
    t.onOpenHeatmap()
    t.onInspectorClose()
    const own = t.put(100, 200, 330)
    t.onStatsFilterTimeline({ mergeKeys: ['A'], pairLabel: 'A' })
    t.onMigratedFilterChange(true)
    assert.equal(t.activeTab.value.taskFilterKeys, null)
    assert.equal(t.activeTab.value.migratedOnlyFilter, true)
    assert.deepEqual(t.placed(), own)
  })
})

describe('saved session', () => {
  it('has the panel width from before Expand report', () => {
    const saved = []
    const scope = {
      _sessionSaveTimer: null, _restoringSession: false, _lastSession: null,
      clearTimeout() {}, setTimeout: f => f(),
      saveFiltersToActiveTab() {}, buildSessionSnapshot: s => s,
      timelineOptions: {}, rightPanelWidth: ref(450), rightPanelPreExpandWidth: ref(380), reportExpanded: ref(false),
      cpuLoadPaneHeight: ref(100), statsSectionHeights: ref({}), tabs: ref([]), activeTabId: ref(1),
      aiPanelRef: ref(null), findingsTriageState: ref(null),
      saveSession: s => { saved.push(s.layout.rightPanelWidth) }, saveSessionOpfs: async () => {},
      saveWindowSession() {}, pruneTraces: async () => {}, tracesInUse: () => [],
    }
    const { scheduleSessionSave } = load(['scheduleSessionSave'], scope)
    scheduleSessionSave()
    scope.rightPanelPreExpandWidth.value = 450
    scope.rightPanelWidth.value = 1571
    scope.reportExpanded.value = true
    scheduleSessionSave()
    assert.deepEqual(saved, [450, 450])
  })
})
