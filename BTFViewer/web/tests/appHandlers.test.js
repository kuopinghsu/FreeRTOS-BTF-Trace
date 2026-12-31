/** Handlers of App.vue, run with stand-ins for what they use. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { gunzipSync } from 'node:zlib'
import { computed, nextTick, ref, shallowRef, watch } from 'vue'

import { parseBtf } from '../src/parser/btfParser.js'
import { buildEvidencePackage, estimateTokens, formatEvidencePackagePreview } from '../src/utils/aiEvidencePackage.js'
import { scoreAgainstBaseline, updateBaselineProfile } from '../src/utils/aiInvestigation.js'
import { budgetTaskRowsFromFindings, queryRawMetric } from '../src/utils/aiTools.js'
import { taskDisplayName, taskLabelForMergeKey } from '../src/utils/colors.js'
import { traceUnitsToNs } from '../src/utils/timeFormat.js'
import { bestFindingScope } from '../src/utils/uxExplore.js'
import { collectTraceAnalysisFindings } from '../src/utils/workflowAnalysis.js'
import { markKind } from '../src/utils/marks.js'
import { mergeSectionCollapsed } from '../src/utils/statsPins.js'
import { applyPortableSession, parsePortableSession, sessionCursorsSlotCount } from '../src/utils/sessionPortable.js'
import { cursorRangeForCursors, summaryInNs, traceSummarySnapshot } from '../src/utils/traceCompare.js'
import { getStatsRange } from '../src/utils/statsRange.js'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')

function found(re, what) {
  const match = re.exec(app)
  assert.ok(match, what)
  return match[0]
}

function load(names, scope, extra = '') {
  const code = names.map(name => found(new RegExp(`^(?:async )?function ${name}\\([\\s\\S]*?^}$`, 'm'), name)).join('\n')
  return new Function(...Object.keys(scope), `${code}\n${extra}\nreturn { ${names.join(', ')} }`)(...Object.values(scope))
}

describe('Show Evidence', () => {
  function evidenceApp(cursors = [null, null, null, null], id = 1) {
    const tab = ref({ id, scopeToCursors: true, cursors })
    const scope = {
      watch,
      activeTab: tab,
      activeTabId: computed(() => tab.value.id),
      cursors: computed({ get: () => tab.value.cursors, set: v => { tab.value.cursors = v } }),
      trace: ref({ timeMin: 0, timeMax: 1000 }),
      findingsShown: ref({ events: [] }),
      appSettings: { maxCursors: 4 },
      timelinePanelRef: ref(null),
      FINDING_SECTION_MAP: {},
      resolveFindingEvidence: finding => ({ ok: true, ns: finding.ns, task: 'A' }),
      highlightForJump() {},
      recordEvidenceJump() {},
      scheduleSessionSave() {},
      showToast() {},
      syncTimelineViewport() {},
    }
    scope.placedCursorTimes = computed(() => scope.cursors.value.filter(c => c != null))
    const limit = found(/^watch\(\[activeTabId, \(\) => placedCursorTimes[\s\S]*?^\}\)$/m, 'limit watch')
    return {
      ...scope, tab,
      ...load(['onShowFindingEvidence', 'onStatsScopeChange'], scope, limit),
      range: () => getStatsRange(tab.value.cursors, tab.value.scopeToCursors),
    }
  }

  it('does not limit the numbers to the span between two findings', async () => {
    const t = evidenceApp()
    for (const ns of [100, 900]) {
      t.onShowFindingEvidence({ ns })
      await nextTick()
      assert.equal(t.range(), null)
    }
    assert.deepEqual(t.placedCursorTimes.value, [100, 900])
  })

  it('does not do so after a change to a trace with one cursor either', async () => {
    const t = evidenceApp([5, null, null, null])
    t.tab.value = { id: 2, scopeToCursors: true, cursors: [50, null, null, null] }
    await nextTick()
    t.onShowFindingEvidence({ ns: 900 })
    await nextTick()
    assert.equal(t.placedCursorTimes.value.length, 2)
    assert.equal(t.range(), null)
  })

  it('leaves the limit of two placed cursors alone', async () => {
    const t = evidenceApp()
    t.cursors.value = [10, 20, null, null]
    t.onStatsScopeChange(true)
    await nextTick()
    t.onShowFindingEvidence({ ns: 900 })
    await nextTick()
    assert.deepEqual(t.range(), { lo: 10, hi: 20, nCursors: 2 })
  })

  it('and every other jump highlight without the toggle of a click', () => {
    const script = app.slice(app.indexOf('<script setup>'))
    assert.deepEqual(script.match(/^.*\bonHighlightClick\(.*$/gm), ['function onHighlightClick(key) {'])
  })
})

describe('Apply cursors', () => {
  const ev = (task, start, duration) => ({ kind: 'exec', task, mk: task, start, stop: start + duration, duration })
  const all = [ev('A[1]', 1000, 50), ev('B[2]', 60000, 20), ev('C[3]', 1010, 30)]

  function findingsApp() {
    const range = ref(null)
    const toasts = []
    const applied = []
    const within = e => !range.value || (e.start >= range.value.lo && e.stop <= range.value.hi)
    const events = computed(() => all.filter(within))
    const scope = {
      computed, ref, shallowRef, watch, bestFindingScope,
      analysisOpen: ref(false),
      findingsAnalysisContext: computed(() => ({ range: range.value })),
      isContextStale: (then, now) => !!then && then.range !== now.range,
      analysisUxEvents: events,
      analysisFindings: computed(() => events.value.map(e => ({ title: `Long slice: ${e.task}`, task: e.task }))),
      analysisScopeLabel: computed(() => (range.value ? ' (C1–C2)' : '')),
      trace: ref({ timeMin: 0, timeMax: 100000 }),
      applyExploreRange: (s) => { applied.push(s.mk); range.value = s },
      showToast: text => toasts.push(text),
    }
    const code = [
      found(/^const findingsContextSnapshot = ref\(null\)[\s\S]*?findingsAnalysisContext\.value\)\)$/m, 'context'),
      found(/^const findingsShown = shallowRef[\s\S]*?^\}\)$/m, 'findingsShown'),
      found(/^function onApplyFindingScope\([\s\S]*?^}$/m, 'onApplyFindingScope'),
    ].join('\n')
    return {
      ...scope, toasts, applied,
      ...new Function(...Object.keys(scope), `${code}
        return { findingsShown, findingsContextSnapshot, onApplyFindingScope }`)(...Object.values(scope)),
    }
  }

  it('goes to the task of each finding of the list, one after the other', async () => {
    const t = findingsApp()
    t.analysisOpen.value = true
    await nextTick()
    const listed = t.findingsShown.value.findings
    assert.equal(listed.length, 3)
    for (const finding of listed) {
      t.onApplyFindingScope(finding)
      await nextTick()
      assert.equal(t.findingsShown.value.findings, listed)
      assert.equal(t.findingsShown.value.scopeLabel, '')
    }
    assert.deepEqual(t.applied, ['A[1]', 'B[2]', 'C[3]'])
    t.onApplyFindingScope({ title: 'Long slice: D[4]', task: 'D[4]' })
    assert.equal(t.applied.length, 3)
    assert.deepEqual(t.toasts, ['No cursor window for this finding'])
  })

  it('and Recalculate lists the findings of the new scope', async () => {
    const t = findingsApp()
    t.analysisOpen.value = true
    await nextTick()
    t.onApplyFindingScope(t.findingsShown.value.findings[1])
    await nextTick()
    t.findingsContextSnapshot.value = { ...t.findingsAnalysisContext.value }
    await nextTick()
    assert.deepEqual(t.findingsShown.value.findings.map(f => f.task), ['B[2]'])
    assert.equal(t.findingsShown.value.scopeLabel, ' (C1–C2)')
    assert.match(app, /@recalculate-context="findingsContextSnapshot = \{ \.\.\.findingsAnalysisContext \}"/)
  })
})

describe('AI evidence package of the notebook', () => {
  it('has the scope of its findings, times in ns and the names of the tasks', async () => {
    const trace = await parseBtf([
      '#version 2.2.0', '#timeScale us',
      '1000,Core_0,0,T,[0/1]A,0,resume,', '1500,Core_0,0,T,[0/1]A,0,preempt,',
      '1700,Core_0,0,T,[0/2]B,0,resume,', '3000,Core_0,0,T,[0/2]B,0,preempt,', '',
    ].join('\n'))
    async function exported(scopeToCursors) {
      const cursors = ref([1000, 1600, null, null])
      const activeTab = ref({ name: 'run.btf', scopeToCursors })
      let blob = null
      const scope = {
        trace: shallowRef(trace), activeTab, cursors, getStatsRange, analysisFindings: ref([]),
        analysisScopeLabel: ref(scopeToCursors ? ' (C1–C2)' : ''), traceHealthResult: ref(null), investigation: ref(null),
        appSettings: {}, buildInvestigationFindings: () => [], investigationFindingExport: f => f,
        buildEvidencePackage, estimateTokens, formatEvidencePackagePreview, summaryInNs, traceSummarySnapshot,
        taskLabelForMergeKey, traceTaskNames: () => [],
        downloadBlob: (b) => { blob = b }, showToast() {}, console: { info() {} },
      }
      load(['onExportAiEvidencePackage'], scope).onExportAiEvidencePackage({ question: 'why' })
      return JSON.parse(await blob.text())
    }
    const full = await exported(false)
    assert.deepEqual([full.scope, full.analysis_range ?? null], ['Full trace', null])
    assert.equal(full.trace.summary.span_ns, 2_000_000)
    assert.equal(full.trace.summary.gap_max_ns, 200_000)
    assert.equal(full.trace.summary.time_scale, 'us')
    assert.deepEqual([...full.entities].sort(), ['A[1]', 'B[2]'])
    const part = await exported(true)
    assert.equal(part.scope, 'C1–C2')
    assert.deepEqual(part.analysis_range, { start: 1000, end: 1600 })
    assert.equal(part.trace.summary.span_ns, 600_000)
  })
})

describe('Import Marks', () => {
  it('leaves out the marks that the trace already has', () => {
    const undone = []
    const toasts = []
    const scope = {
      activeTab: ref({ markNextId: 4 }),
      marks: ref([
        { id: 1, type: 'bookmark', ns: 5, label: 'a' },
        { id: 2, type: 'annotation', ns: 6, label: 'b' },
        { id: 3, type: 'measurement', ns: 7, end: 9, label: '' },
      ]),
      markKind, pushUndoSnapshot: () => undone.push(1), showToast: text => toasts.push(text),
    }
    const { onImportMarks } = load(['onImportMarks'], scope)
    const same = scope.marks.value.map(({ id: _id, ...mark }) => ({ row: '', ...mark }))
    onImportMarks(same, 'marks.csv')
    assert.equal(scope.marks.value.length, 3)
    assert.equal(undone.length, 0)
    const annotation = { type: 'annotation', ns: 5, label: 'c' }
    onImportMarks([...same, annotation, annotation, { ...same[2], row: 'T' }], 'marks.csv')
    assert.deepEqual(scope.marks.value.map(m => [m.id, m.ns]), [[1, 5], [4, 5], [2, 6], [3, 7], [5, 7]])
    assert.equal(undone.length, 1)
    assert.deepEqual(toasts, ['Imported 0 mark(s) from marks.csv', 'Imported 2 mark(s) from marks.csv'])
  })
})

describe('regression baseline of Trace Compare', () => {
  function baselineApp(traces, { full = false } = {}) {
    let stored = {}
    const toasts = []
    const scope = {
      tabs: ref(traces.map((trace, i) => ({ id: i + 1, trace }))),
      appSettings: {}, traceUnitsToNs, collectTraceAnalysisFindings, budgetTaskRowsFromFindings, queryRawMetric,
      updateBaselineProfile, scoreAgainstBaseline, taskDisplayName,
      loadAiBaselineProfile: () => stored,
      saveAiBaselineProfile: (p) => {
        if (full) return false
        stored = p
        return true
      },
      showToast: text => toasts.push(text),
    }
    const names = ['buildAiTaskMetricsSnapshot', 'updateAiBaselineFromTrace', 'onCompareSaveBaseline', 'onCompareScoreBaseline']
    return { toasts, stored: () => stored, ...load(names, scope) }
  }

  it('is the one of Trace A, in microseconds', async () => {
    const gz = readFileSync(new URL('../../../tracedata/example-2cores.btf.gz', import.meta.url))
    const trace = await parseBtf(gunzipSync(gz).toString('utf8'))
    const t = baselineApp([trace])
    t.onCompareSaveBaseline(1)
    assert.match(t.toasts.pop(), /^Saved Trace A/)
    const { tasks } = t.buildAiTaskMetricsSnapshot(trace)
    assert.ok(Object.keys(tasks).length > 1)
    assert.deepEqual(Object.keys(t.stored().tasks), Object.keys(tasks))
    const [task, metrics] = Object.entries(tasks)[0]
    assert.equal(trace.timeScale, 'us')
    assert.equal(metrics.wcet_us, queryRawMetric(trace, task, 'execution').data.max)
    t.onCompareScoreBaseline(1)
    assert.match(t.toasts.pop(), /metric score\(s\)/)
    const blocked = baselineApp([trace], { full: true })
    blocked.onCompareSaveBaseline(1)
    assert.deepEqual(blocked.toasts, ['Nothing was saved: the storage of the browser is full or blocked.'])
    // The baseline has whole traces, so the AI tool scores the whole trace too.
    const tool = found(/^ {2}if \(name === AI_TOOL_BASELINE_SCORE\) \{[\s\S]*?^ {2}\}$/m, 'baseline_score')
    assert.match(tool, /buildAiTaskMetricsSnapshot\(trace\.value, task, \{ findings: analysisFindings\.value \}\)/)
  })

  it('says when there is nothing to save or to score', async () => {
    const trace = await parseBtf('#version 2.2.0\n#timeScale us\n1,Core_0,0,T,IDLE0[1],0,resume,\n9,Core_0,0,T,IDLE0[1],0,preempt,\n')
    const t = baselineApp([trace])
    t.onCompareSaveBaseline(1)
    t.onCompareScoreBaseline(1)
    assert.deepEqual(t.toasts, [
      'Nothing was saved: the Analysis Findings of Trace A name no task.',
      'Nothing to score: the Analysis Findings of Trace A name no task.',
    ])
    assert.deepEqual(t.stored(), {})
  })
})

describe('Trace Compare', () => {
  const tab = (id, name) => ({ id, name, trace: { name }, cursors: [] })

  function compareApp(tabs) {
    const scope = {
      tabs: ref(tabs),
      activeTabId: ref(1),
      cursorRangeForCursors,
      traceSummarySnapshot: trace => ({ name: trace.name }),
      stored: [],
      updateAiBaselineFromTrace: trace => scope.stored.push(trace.name),
      comparePerformanceTabs: (a, b) => [a.name, b.name],
      buildAllCompareTables: () => ({}),
      buildCompareCsv: () => '',
      traceTaskNames: () => [],
      appSettings: {},
    }
    return new Function(...Object.keys(scope), `let lastAiCompare = null
      ${['resolveAiTabRef', 'compareAiPerformance', 'compareAiTabs', 'buildAiCompareContext', 'onTraceCompared']
        .map(name => found(new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm'), name)).join('\n')}
      return { compareAiPerformance, buildAiCompareContext, onTraceCompared, stored, last: () => lastAiCompare }`)(...Object.values(scope))
  }

  it('remembers the compared traces for the AI tools', () => {
    for (const tabs of [[tab(1, 'A'), tab(2, 'B')], [tab(1, 'A'), tab(2, 'B'), tab(3, 'C')]]) {
      const byDialog = compareApp(tabs)
      byDialog.onTraceCompared({ idA: 1, idB: 2 })
      assert.deepEqual(byDialog.last(), ['A', 'B'])
      const byAi = compareApp(tabs)
      byAi.buildAiCompareContext(2, 1)
      assert.deepEqual(byAi.last(), ['B', 'A'])
      // Only "Save baseline" and the tools of the model change the baseline.
      assert.deepEqual([...byDialog.stored, ...byAi.stored], [])
      byAi.compareAiPerformance('0', '1')
      assert.deepEqual(byAi.stored, ['A', 'B'])
    }
  })

  it('still reads the numbers of the model as positions', () => {
    const t = compareApp([tab(1, 'A'), tab(2, 'B'), tab(3, 'C')])
    assert.deepEqual(t.compareAiPerformance('0', '1'), ['A', 'B'])
    assert.throws(() => t.compareAiPerformance('1', '1'), /different traces/)
  })
})

describe('several trace files', () => {
  async function opened(files) {
    const loaded = []
    const errors = []
    const scope = {
      BTF_MAX_INPUT_BYTES: 1000,
      readTraceData: async (name, read) => {
        const file = read()
        if (file.cancel) throw Object.assign(new Error('stopped'), { name: 'AbortError' })
        if (file.damaged) throw new Error('unexpected end of file')
        return [file]
      },
      onTracesLoaded: async ({ sourceName }) => { loaded.push(sourceName); return true },
      onFileError: message => errors.push(message),
    }
    await load(['loadTraceFile', 'loadTraceFiles'], scope).loadTraceFiles(files)
    return { loaded, errors }
  }

  it('opens the files after a damaged one', async () => {
    const { loaded, errors } = await opened([{ name: 'bad.btf.gz', damaged: true }, { name: 'a.btf' }, { name: 'b.btf' }])
    assert.deepEqual(loaded, ['a.btf', 'b.btf'])
    assert.equal(errors.length, 1)
    assert.match(errors[0], /bad\.btf\.gz/)
  })

  it('stops when the user cancels', async () => {
    const { loaded, errors } = await opened([{ name: 'a.btf' }, { name: 'b.btf', cancel: true }, { name: 'c.btf' }])
    assert.deepEqual(loaded, ['a.btf'])
    assert.deepEqual(errors, [])
  })

  it('tells a cancelled parse from a damaged trace', async () => {
    async function outcome(cancel) {
      const scope = {
        BTF_MAX_EXPANDED_BYTES: 1000,
        LOADING_STAGES: {},
        TraceWorkerTransportError: class extends Error {},
        loading: ref(false),
        loadingFileName: ref(''),
        requestAnimationFrame: done => done(),
        paintLoadingProgress() {},
        showParseError() {},
        dismissLoadingOverlay() {},
        createTraceWorker: async () => null,
      }
      const run = new Function(...Object.keys(scope), `let _traceParse = null
        async function parseTraceOnMainThread() { if (${cancel}) _traceParse.abort(); throw new Error('bad') }
        ${found(/^async function loadOneTrace\([\s\S]*?^}$/m, 'loadOneTrace')}
        return loadOneTrace`)(...Object.values(scope))
      return run({ text: 'x', name: 'a.btf' })
    }
    assert.equal(await outcome(false), false)
    assert.equal(await outcome(true), null)
  })
})

describe('opened trace', () => {
  it('keeps CPU Load as the user left it', () => {
    const timelineOptions = { showCpuLoad: false }
    const { finishTraceLoadTab } = load(['finishTraceLoadTab'], {
      timelineOptions, selectedTaskFromHighlight: () => null,
      loading: ref(true), loadingPct: ref(0), loadingMsg: ref(''),
    })
    finishTraceLoadTab({})
    assert.equal(timelineOptions.showCpuLoad, false)
  })
})

describe('Focus Mode', () => {
  function focusApp() {
    const scope = {
      focusMode: ref(true), rightPanelTab: ref('stats'), rightPanelCollapsed: ref(false), reportExpanded: ref(false),
      reportExpandTabAllowed: () => true, eclipseHost: ref(false), trace: ref({}), activeTabId: ref(1),
      pendingStatsSection: ref(null), appSettings: { showStats: true, showFind: true }, findPanelRef: ref(null),
      evidenceHistory: ref([]), timelinePanelRef: ref(null),
      nextTick() {}, syncTimelineViewport() {}, highlightForJump() {},
    }
    scope.setFocusMode = on => { scope.focusMode.value = on }
    return {
      ...scope,
      ...load(['selectRightPanelTab', 'openAnalysisTab', 'openStatsSection', 'focusFindPanel',
        'focusStatisticsPanel', 'restoreEvidenceJump'], scope),
    }
  }

  it('ends when the user asks for a panel', () => {
    for (const [ask, tab] of [[t => t.focusFindPanel(), 'find'], [t => t.openAnalysisTab('ai'), 'ai'],
      [t => t.openStatsSection('cores'), 'stats']]) {
      const t = focusApp()
      ask(t)
      assert.equal(t.focusMode.value, false)
      assert.equal(t.rightPanelTab.value, tab)
    }
  })

  it('stays when a trace is opened or the evidence bar steps back', () => {
    const t = focusApp()
    t.focusStatisticsPanel(true)
    t.rightPanelTab.value = 'marks'
    t.restoreEvidenceJump({ time: 5, stats_section: 'cores' })
    assert.equal(t.focusMode.value, true)
    assert.equal(t.rightPanelTab.value, 'stats')
    assert.equal(t.pendingStatsSection.value.options.id, 'cores')
    assert.equal('keepFocusMode' in t.pendingStatsSection.value.options, false)
  })
})

describe('Tab in Core View', () => {
  it('stays on the cores that the Core Filter shows', () => {
    const segs = [['A', 'Core_0'], ['B', 'Core_0'], ['A', 'Core_1'], ['C', 'Core_1']]
      .map(([task, core], i) => ({ task, core, start: i * 10, end: i * 10 + 5 }))
    const trace = {
      coreNames: ['Core_0', 'Core_1'],
      coreTaskOrder: new Map([['Core_0', ['A', 'B']], ['Core_1', ['A', 'C']]]),
    }
    const pick = (highlighted, highlightKey = null) => {
      const highlightSegment = ref(highlighted)
      const { cycleHighlightedSegment } = load(['_sameSegment', 'cycleHighlightedSegment'], {
        trace: ref(trace), highlightSegment, pinnedHighlightKey: ref(null),
        timelineOptions: { viewMode: 'core', highlightKey, coreFilterKeys: ['Core_1'] },
        timelinePanelRef: ref({ getCoreAtViewportCenter: () => 'Core_1', scrollToSegmentIfNeeded() {} }),
        _navCache: { segs }, _ensureNavCache() {}, _earliestMarkerInViewport: () => 0,
        taskMergeKey: t => t, normalizeTaskFilterText: () => '',
        rawTaskNameMatchesTextFilter: () => true, taskPassesRowFilter: () => true,
      })
      cycleHighlightedSegment(true)
      return highlightSegment.value
    }
    assert.deepEqual(pick(null), segs[2])
    // A task locked in the Legend that ran on the hidden core first.
    assert.deepEqual(pick(null, 'A'), segs[3])
    // A segment selected before its core was hidden.
    assert.deepEqual(pick(segs[0]), segs[3])
  })
})

describe('workspace', () => {
  it('restores which Statistics sections are open', () => {
    const appSettings = { maxCursors: 4, statsSectionCollapsed: mergeSectionCollapsed({ cores: true, tasks: true }) }
    let saved = 0
    const { applyWorkspaceRestore } = load(['applyWorkspaceRestore'], {
      activeTab: ref({ trace: null, cursors: [], statsSectionCollapsed: { tasks: true } }),
      appSettings, parsePortableSession, sessionCursorsSlotCount, applyPortableSession, mergeSectionCollapsed,
      timelineOptions: {}, tabs: ref([]),
      saveSettings: () => { saved++ },
      syncFiltersFromTab() {}, nextTick() {}, showToast() {}, scheduleSessionSave() {},
    })
    applyWorkspaceRestore({ view_state: { version: 3, statsSectionCollapsed: { cores: false, tasks: false } } })
    assert.equal(appSettings.statsSectionCollapsed.cores, false)
    assert.equal(appSettings.statsSectionCollapsed.tasks, false)
    assert.ok(saved)
    applyWorkspaceRestore({ view_state: { version: 3 } })
    assert.equal(appSettings.statsSectionCollapsed.cores, false)
  })

  it('has its warnings in the last message', () => {
    const toasts = []
    const meta = { _versionWarning: 'Unrecognized BTF version: x', _timestampWarning: 'Skipped 2 line(s).' }
    const { applyWorkspaceRestore } = load(['applyWorkspaceRestore'], {
      activeTab: ref({ trace: { meta } }),
      showToast: (...args) => toasts.push(args), scheduleSessionSave() {},
    })
    applyWorkspaceRestore({ warnings: ['embedded trace hash does not match the manifest'], read_only: true, health: {} })
    assert.equal(toasts.length, 1)
    assert.equal(toasts[0][0], 'Warning: Unrecognized BTF version: x; Skipped 2 line(s); '
      + 'embedded trace hash does not match the manifest; '
      + 'workspace written by a newer BTFViewer \u2014 opened read-only. '
      + 'Workspace opened \u2014 restored trace only; also carries trace health')
    assert.equal(toasts[0][1], 'error')
  })

  it('gets the statistics report whatever page is open', async () => {
    const panel = { exportHtml: ({ returnHtml, anonymize }) => `${returnHtml} ${anonymize}` }
    const workspaceReportMounted = ref(false)
    const workspaceReportRef = ref(null)
    // The template mounts the hidden panel.
    watch(workspaceReportMounted, on => { workspaceReportRef.value = on ? panel : null })
    const statsPanelRef = ref(null)
    const { workspaceReportHtml } = load(['workspaceReportHtml'], {
      statsPanelRef, workspaceReportMounted, workspaceReportRef, nextTick,
    })
    assert.equal(await workspaceReportHtml(true), 'true true')
    assert.equal(workspaceReportMounted.value, false)
    statsPanelRef.value = { exportHtml: () => 'open page' }
    assert.equal(await workspaceReportHtml(false), 'open page')
    assert.match(app, /v-if="workspaceReportMounted"\n\s*hidden\n\s*>\n\s*<StatisticsPanel\n\s*ref="workspaceReportRef"/)
  })
})
