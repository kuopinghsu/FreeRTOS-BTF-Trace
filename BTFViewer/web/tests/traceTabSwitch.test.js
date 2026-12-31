/** What happens to filters, tag settings, the view and the demo's AI case when
 *  the trace in front changes: the functions of App.vue with real Vue refs. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { computed, nextTick, reactive, ref, watch } from 'vue'

import { useTraceTabs } from '../src/composables/useTraceTabs.js'
import {
  evidenceNavState, formatEvidenceInspector, pushEvidenceEntry, readableEvidenceEntry, stepEvidenceHistory,
} from '../src/utils/evidenceHistory.js'
import { isRestorableViewport } from '../src/utils/sessionStore.js'
import { expandedReportWidth, REPORT_EXPAND_FRACTION, REPORT_EXPAND_MIN_TIMELINE } from '../src/utils/uiTheme.js'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')

function match(re) {
  const found = re.exec(app)
  assert.ok(found, String(re))
  return found[0]
}

const fn = name => match(new RegExp(`^(?:async )?function ${name}\\([\\s\\S]*?^}$`, 'm'))

function run(code, scope, names) {
  return new Function(...Object.keys(scope), `${code}\nreturn { ${names.join(', ')} }`)(...Object.values(scope))
}

/** The tabs of the app, and `open(name, saved)` with the real attachParsedTrace. */
function tabsApp({ linked = false, restoring = false } = {}) {
  const tabs = useTraceTabs()
  const nothing = () => {}
  const saved = {}
  const zooms = []
  const scope = {
    ...tabs, watch, nextTick, isRestorableViewport, zooms,
    _restoringSession: restoring,
    _navCache: null, _lastSession: null, _cpuLoadUserSized: false,
    timelineOptions: reactive({
      tagRepresentations: {}, taskFilterText: '', migratedOnlyFilter: false, taskFilterKeys: null,
      heatmapFilterLabel: null, coreFilterKeys: null, layoutRev: 0,
    }),
    appSettings: { linkCompareViewports: linked, maxCursors: 4, statsPinnedSections: ['exec'] },
    timelinePanelRef: ref({ zoomToTimeRange: (lo, hi) => zooms.push([lo, hi]) }),
    takeTabState: key => saved[key],
    applyTabState: (tab, state) => Object.assign(tab, state),
    traceKey: name => name,
    markRaw: t => t,
    selectedTaskFromHighlight: () => null,
    LOADING_STAGES: {},
    putTrace: async () => {},
  }
  for (const name of [
    'inspectorOpen', 'inspectorFocusPair', 'analysisOpen', 'findingsTriageState', 'findingsSelectedId',
    'notebookProposal', 'notebookCollab', 'aiPanelRef', 'loadingPhase',
  ]) scope[name] = ref(null)
  for (const name of [
    'defaultTriageState', 'applyTimelineViewport', 'scheduleRender', 'autofitCpuLoadPaneHeight', 'resizeTabCursors',
    'paintLoadingProgress', 'finishTraceLoadTab', 'focusStatisticsPanel', 'scheduleSessionSave', 'notifyViewerHost',
    'showToast', 'recomputeFind', 'dismissLoadingOverlay',
  ]) scope[name] = nothing
  const code = [
    fn('saveFiltersToActiveTab'), fn('syncFiltersFromTab'),
    match(/^let _openedTabId = null$/m),
    match(/^watch\(activeTabId, \(newId, oldId\)[\s\S]*?^}\)$/m),
    fn('attachParsedTrace').replace(/await import\('\.\/parser\/tracePack\.js'\)/, '{}'),
  ].join('\n')
  const { attachParsedTrace } = run(code, scope, ['attachParsedTrace'])
  return {
    ...scope,
    async open(name, state = null, trace = { timeMin: 0, timeMax: 1000 }) {
      if (state) saved[name] = state
      await attachParsedTrace(name, { segStore: {}, ...trace })
      return tabs.activeTab.value
    },
    async select(tab) {
      tabs.activeTabId.value = tab.id
      await nextTick()
      await nextTick()
    },
  }
}

const settings = tab => [tab.taskFilterText, tab.migratedOnlyFilter, tab.coreFilterKeys ?? null, { ...tab.tagRepresentations }]

describe('filters and tag settings of a trace', () => {
  const ofA = { taskFilterText: 'Sensor', migratedOnlyFilter: true, coreFilterKeys: ['Core_0'], tagRepresentations: { tag0_event: { alias: 'memory usage' } } }
  const ofB = { taskFilterText: 'Motor', tagRepresentations: { tag1_event: { alias: 'speed' } } }
  const wantA = ['Sensor', true, ['Core_0'], ofA.tagRepresentations]
  const wantB = ['Motor', false, null, ofB.tagRepresentations]

  it('stay with their tab when tabs are restored one after the other', async () => {
    const t = tabsApp({ restoring: true })
    const a = await t.open('a.btf', ofA)
    const b = await t.open('b.btf', ofB)
    assert.deepEqual(settings(a), wantA)
    assert.deepEqual(settings(b), wantB)
    assert.equal(t.timelineOptions.taskFilterText, 'Motor')
  })

  it('stay when another trace is opened, also as they are on screen only', async () => {
    const t = tabsApp()
    const a = await t.open('a.btf')
    Object.assign(t.timelineOptions, structuredClone(ofA))
    await t.open('b.btf')
    assert.deepEqual(settings(a), wantA)
    assert.equal(t.timelineOptions.taskFilterText, '')
    await t.select(a)
    assert.equal(t.timelineOptions.taskFilterText, 'Sensor')
    assert.deepEqual({ ...t.timelineOptions.tagRepresentations }, ofA.tagRepresentations)
  })

  it('are saved by a switch, also after the trace in front was opened again', async () => {
    const t = tabsApp()
    const a = await t.open('a.btf', ofA)
    const b = await t.open('b.btf', ofB)
    await t.open('b.btf', ofB)
    await t.select(a)
    t.timelineOptions.taskFilterText = 'changed'
    await t.select(b)
    assert.equal(a.taskFilterText, 'changed')
    assert.deepEqual(settings(b), wantB)
  })
})

describe('evidence bar', () => {
  it('goes back and forward within the trace in front', async () => {
    const t = tabsApp()
    const jumps = []
    const scope = {
      evidenceHistory: t.evidenceHistory, pushEvidenceEntry, stepEvidenceHistory, evidenceNavState,
      suspendReportExpansionForEvidence() {},
      restoreEvidenceJump: entry => jumps.push(entry?.time),
    }
    const names = ['recordEvidenceJump', 'stepEvidenceBack', 'stepEvidenceForward']
    const bar = run(names.map(fn).join('\n'), scope, names)
    const nav = () => {
      const { can_back: back, can_forward: forward, current } = evidenceNavState(t.evidenceHistory.value)
      return [back, forward, current?.time ?? null]
    }
    const a = await t.open('a.btf')
    bar.recordEvidenceJump({ time: 10 })
    bar.recordEvidenceJump({ time: 20 })
    await t.open('b.btf')
    assert.deepEqual(nav(), [false, false, null])
    bar.recordEvidenceJump({ time: 5000 })
    assert.deepEqual(nav(), [false, false, 5000])
    await t.select(a)
    assert.deepEqual(nav(), [true, false, 20])
    bar.stepEvidenceBack()
    bar.stepEvidenceForward()
    assert.deepEqual(jumps, [10, 20])
  })

  it('shows the name of the task and the time with its unit', () => {
    const mk = '\x00151\x00Med'
    const entry = { time: 1705686, task: mk, source_metric: 'Finding' }
    const evidenceHistory = ref(pushEvidenceEntry(null, entry))
    const appSettings = reactive({ timeDecimals: 3 })
    const { evidenceInspectorText: text } = run(
      match(/^const evidenceInspectorText = computed\([\s\S]*?\)\)\)$/m), {
        computed, evidenceHistory, appSettings, evidenceNavState, readableEvidenceEntry, formatEvidenceInspector,
        trace: ref({ timeScale: 'us', taskRepr: new Map([[mk, '[0/151]Med']]) }),
      }, ['evidenceInspectorText'])
    assert.equal(text.value, 'Task: Med[151] · Source: Finding · Time: 1.706 s')
    appSettings.timeDecimals = 1
    assert.equal(text.value, 'Task: Med[151] · Source: Finding · Time: 1.7 s')
    // Back and Forward still go by the key.
    assert.deepEqual(evidenceNavState(evidenceHistory.value).current, entry)
    evidenceHistory.value = pushEvidenceEntry(null, { time: 5, task: 'Med[151]' })
    assert.equal(text.value, 'Task: Med[151] · Time: 5.0 µs')
  })
})

describe('Link A/B timeline zoom', () => {
  async function two(options) {
    const t = tabsApp(options)
    const a = await t.open('a.btf')
    Object.assign(a.timelineViewport, { timeStart: 400, timeEnd: 600 })
    const b = await t.open('b.btf', null, { timeMin: 10000, timeMax: 20000 })
    return { t, a, b }
  }

  it('shows the same part of the other trace after a switch', async () => {
    const { t, a, b } = await two({ linked: true })
    // A trace that was just opened keeps its own view.
    assert.deepEqual(t.zooms, [])
    Object.assign(b.timelineViewport, { timeStart: 12000, timeEnd: 13000 })
    await t.select(a)
    await t.select(b)
    assert.deepEqual(t.zooms, [[200, 300], [14000, 16000]])
  })

  it('does nothing when off, for a view never shown, and while the session is restored', async () => {
    const off = await two({})
    await off.t.select(off.a)
    assert.deepEqual(off.t.zooms, [])
    const fresh = await two({ linked: true })
    await fresh.t.select(fresh.a)
    assert.deepEqual(fresh.t.zooms, [])
    const restoring = await two({ linked: true, restoring: true })
    Object.assign(restoring.b.timelineViewport, { timeStart: 12000, timeEnd: 13000 })
    await restoring.t.select(restoring.a)
    assert.deepEqual(restoring.t.zooms, [])
  })
})

describe('AI case of a demo', () => {
  function demo(panel = null) {
    const aiPanelRef = ref(panel)
    const code = [match(/^let _stopDemoAiCaseWatch = null$/m), fn('seedDemoAiCase'), fn('dropDemoAiCase')].join('\n')
    return { aiPanelRef, ...run(code, { aiPanelRef, nextTick, watch }, ['seedDemoAiCase', 'dropDemoAiCase']) }
  }
  const panelLog = () => {
    const got = []
    return { got, restoreInvestigation: (aiCase, options) => got.push([aiCase, options]) }
  }

  it('reaches a panel that is there already, once', async () => {
    const first = panelLog()
    const d = demo(first)
    d.seedDemoAiCase('case')
    await nextTick()
    assert.deepEqual(first.got, [['case', { replace: true }]])
    const later = panelLog()
    d.aiPanelRef.value = later
    await nextTick()
    await nextTick()
    assert.deepEqual(later.got, [])
  })

  it('waits for the panel, but not longer than the demo', async () => {
    const d = demo()
    d.seedDemoAiCase('case')
    const panel = panelLog()
    d.aiPanelRef.value = panel
    await nextTick()
    await nextTick()
    assert.deepEqual(panel.got, [['case', { replace: true }]])

    const over = demo()
    over.seedDemoAiCase('case')
    over.dropDemoAiCase()
    const next = panelLog()
    over.aiPanelRef.value = next
    await nextTick()
    await nextTick()
    assert.deepEqual(next.got, [])
    assert.match(fn('stopDemo'), /dropDemoAiCase\(\)/)
    assert.match(fn('startDemoPack'), /finally \{\s*if \(_demoRunner === runner\) \{\s*dropDemoAiCase\(\)/)
  })
})

describe('the demo stays on its trace', () => {
  /** The demo host of the app; opening a file called `bad` fails. */
  function demoApp({ restoring = false } = {}) {
    const tabs = useTraceTabs()
    const toasts = []
    const loads = []
    const scope = {
      ...tabs, watch, nextTick, restoring,
      showToast: text => toasts.push(text),
      demoSleep: () => new Promise(resolve => setTimeout(resolve, 1)),
      loadTraceFile: async (file) => {
        loads.push(file.name)
        if (file.name === 'bad') return false
        tabs.openTab(file.name)
        await nextTick()
        return true
      },
    }
    for (const name of [
      'demoRunning', 'demoPaused', 'demoStatusText', 'demoMessageText', 'demoNav', 'demoVoiceLangs',
    ]) scope[name] = ref(null)
    for (const name of [
      'dropDemoAiCase', 'disarmDemoNav', 'releasePointer', 'demoWaitLoading', 'onFit', 'demoPointerBox', 'demoSetPanel',
    ]) scope[name] = () => {}
    const code = [
      'let _demoRunner = null, _demoTabId = null, _demoEscAt = 0, _restoringSession = restoring',
      match(/^watch\(activeTabId, \(id\) => \{[\s\S]*?^}\)$/m), fn('stopDemo'), fn('demoHost'),
      `function start() {
        stopDemo()
        const runner = { aborted: false, abort() { runner.aborted = true } }
        _demoRunner = runner
        return runner
      }
      const restored = () => { _restoringSession = false }`,
    ].join('\n')
    return { ...tabs, toasts, loads, ...run(code, scope, ['start', 'stopDemo', 'demoHost', 'restored']) }
  }

  it('ends when another trace comes to the front or its tab is closed', async () => {
    const t = demoApp()
    const other = t.openTab('mine.btf')
    for (const leave of [
      () => { t.activeTabId.value = other.id },
      () => t.closeTab(t.activeTabId.value),
    ]) {
      const runner = t.start()
      await t.demoHost().loadTraceFile({ name: 'demo.btf' })
      await nextTick()
      assert.equal(runner.aborted, false)
      assert.equal(t.activeTab.value.name, 'demo.btf')
      leave()
      await nextTick()
      assert.equal(runner.aborted, true)
      assert.equal(t.toasts.pop(), 'Demo stopped: another trace is in front')
    }
  })

  it('goes on when a tab behind it is closed', async () => {
    const t = demoApp()
    const other = t.openTab('mine.btf')
    const runner = t.start()
    await t.demoHost().loadTraceFile({ name: 'demo.btf' })
    t.closeTab(other.id)
    await nextTick()
    assert.equal(runner.aborted, false)
  })

  it('does not play on another trace when its own does not open', async () => {
    const t = demoApp()
    t.openTab('mine.btf')
    const runner = t.start()
    await t.demoHost().loadTraceFile({ name: 'bad' })
    assert.equal(runner.aborted, true)
  })

  it('waits for the traces of the last session', async () => {
    const t = demoApp({ restoring: true })
    const runner = t.start()
    const opened = t.demoHost().loadTraceFile({ name: 'demo.btf' })
    t.openTab('mine.btf')
    await new Promise(resolve => setTimeout(resolve, 5))
    assert.deepEqual(t.loads, [])
    t.restored()
    await opened
    await nextTick()
    assert.deepEqual([t.activeTab.value.name, runner.aborted], ['demo.btf', false])
  })
})

describe('AI proposals for the notebook', () => {
  it('are not asked for while the answer to another trace is under way', async () => {
    const toasts = []
    const asked = []
    const notebookCollab = ref(null)
    const aiPanelRequestState = ref({ busy: true })
    const scope = {
      trace: ref({}), appSettings: {}, nextTick, notebookCollab, aiPanelRequestState,
      analysisFindings: ref([]), investigation: ref({}), rightPanelTab: ref('stats'), notebookDialogOpen: ref(false),
      aiPanelRef: ref({ askNotebook: async (prompt) => { asked.push(prompt); return 'answer' } }),
      NB_AI_ACTION_PROMPTS: { gather_evidence: 'Gather' },
      showToast: text => toasts.push(text),
      ensureInvestigation() {}, collaborateContext() {}, collaborateDigest() {}, collaborateHeader() {},
      looksLikeTruncatedProposal: () => false,
    }
    const { onNotebookCollaborate } = run(
      `${fn('aiBusyNotice')}\n${fn('onNotebookCollaborate')}`, scope, ['onNotebookCollaborate'])
    await onNotebookCollaborate({ action: 'gather_evidence' })
    assert.equal(notebookCollab.value, null)
    assert.deepEqual([asked, toasts], [[], ['The AI Assistant is still working on the last question.']])
    aiPanelRequestState.value = { busy: false }
    await onNotebookCollaborate({ action: 'gather_evidence' })
    assert.deepEqual(asked, ['Gather'])
    assert.equal(notebookCollab.value.lastReplyText, 'answer')
  })

  it('refine the question as typed, which is not saved', async () => {
    const investigation = ref({ title: 'a.btf' })
    const sent = []
    const scope = {
      trace: ref({}), appSettings: {}, nextTick, investigation, aiPanelRequestState: ref({ busy: false }),
      notebookCollab: ref(null), analysisFindings: ref([]), rightPanelTab: ref('stats'),
      notebookDialogOpen: ref(false), NB_AI_ACTION_PROMPTS: {}, showToast() {}, ensureInvestigation() {},
      aiPanelRef: ref({ askNotebook: async (prompt, digest) => { sent.push(digest); return '' } }),
      collaborateContext: inv => inv.title, collaborateDigest: ctx => ctx, collaborateHeader: inv => inv.title,
      looksLikeTruncatedProposal: () => false, parseQuestionSuggestion: () => '',
    }
    const { onNotebookCollaborate } = run(
      `${fn('aiBusyNotice')}\n${fn('onNotebookCollaborate')}`, scope, ['onNotebookCollaborate'])
    await onNotebookCollaborate({ action: 'refine_question', question: 'Why late?' })
    await onNotebookCollaborate({ action: 'refine_question' })
    assert.deepEqual(sent, ['Why late?', 'a.btf'])
    assert.equal(investigation.value.title, 'a.btf')
  })
})

describe('A question while the AI is busy', () => {
  it('is not dropped without a word', async () => {
    const calls = []
    const aiPanelRequestState = ref({ busy: true })
    const ask = name => async () => { calls.push(name) }
    const scope = {
      nextTick, aiPanelRequestState, appSettings: {}, compareOpen: ref(true), saveSettings() {},
      openSettingsDialog() {}, openAnalysisTab() {}, AI_TEMPLATE_QUESTIONS: [], cursors: ref([]),
      aiPanelRef: ref({
        askTemplate: ask('template'), askCompare: ask('compare'), askValidateExperiment: ask('validate') }),
      showToast: text => calls.push(text),
    }
    const names = ['focusAiAndAsk', 'queryCompareWithAi', 'queryValidateExperimentWithAi']
    const t = run([...names, 'aiBusyNotice'].map(fn).join('\n'), scope, names)
    const askAll = async () => {
      calls.length = 0
      await t.focusAiAndAsk({ template: 'findings', prompt: 'Why?' })
      await t.queryCompareWithAi({ idA: 1, idB: 2 })
      await t.queryValidateExperimentWithAi({ idA: 1, idB: 2 })
      return [...calls]
    }
    assert.deepEqual(await askAll(), Array(3).fill('The AI Assistant is still working on the last question.'))
    aiPanelRequestState.value = { busy: false }
    assert.deepEqual(await askAll(), ['template', 'compare', 'validate'])
  })
})

describe('Expand report', () => {
  it('follows the size of the window', () => {
    const window = { innerWidth: 1800 }
    const scope = {
      computed, ref, window, expandedReportWidth, REPORT_EXPAND_FRACTION,
      reportExpanded: ref(true), rightPanelPreExpandWidth: ref(400), rightPanelWidth: ref(400),
    }
    const code = [
      match(/^const windowWidth = .*$/m), match(/^const effectiveRightPanelWidth = [\s\S]*?^}\)$/m),
      fn('applyExpandedReportWidth'), fn('onWorkspaceResize'),
    ].join('\n')
    const { effectiveRightPanelWidth, onWorkspaceResize } = run(code, scope, ['effectiveRightPanelWidth', 'onWorkspaceResize'])
    for (const width of [1800, 900, 1500]) {
      window.innerWidth = width
      onWorkspaceResize()
      assert.equal(effectiveRightPanelWidth.value, expandedReportWidth(width))
      assert.ok(width - effectiveRightPanelWidth.value >= REPORT_EXPAND_MIN_TIMELINE)
    }
  })
})
