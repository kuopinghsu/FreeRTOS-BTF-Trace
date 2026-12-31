/** Jumps from Statistics, plots without samples, and what a section keeps:
 *  the functions of the components, run with stand-ins for what they use. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { topFindingsForStart } from '../src/utils/investigationNotebook.js'
import { segOpenAtEnd } from '../src/utils/statsAnalysis.js'
import { STATS_PINNABLE_SECTIONS, STATS_SECTION_CATEGORY } from '../src/utils/statsPins.js'
import { SYMPTOM_CARDS, recommendSymptomFromFinding, symptomSectionId } from '../src/utils/statsSymptomLanding.js'
import { preemptionPairs, preemptorRanking } from '../src/utils/uxExplore.js'

const read = name => readFileSync(new URL(`../src/${name}`, import.meta.url), 'utf8')
const app = read('App.vue')
const panel = read('components/StatisticsPanel.vue')

/** The source of a top-level function of a component. */
function source(text, name) {
  const found = new RegExp(`^(?:async )?function ${name}\\([\\s\\S]*?^}$`, 'm').exec(text)
  assert.ok(found, name)
  return found[0]
}

function load(text, names, scope) {
  const code = names.map(name => source(text, name)).join('\n')
  return new Function(...Object.keys(scope), `${code}\nreturn { ${names.join(', ')} }`)(...Object.values(scope))
}

function highlightApp() {
  const scope = {
    trace: { value: { segByMergeKey: new Map([['A', []], ['B', []]]) } },
    activeTab: { value: {} },
    _captureInspectorRestoreSnapshot() {},
    pinnedHighlightKey: { value: null },
    highlightSegment: { value: null },
    timelineOptions: {},
    timelinePanelRef: { value: null },
    appSettings: { maxCursors: 4 },
    cursors: { value: [] },
    resolved: [],
    taskMergeKey: task => task,
    scheduleRender() {},
    autofitCpuLoadPaneHeight() {},
    onStatsScopeChange() {},
    syncTimelineViewport() {},
    scheduleSessionSave() {},
    saveFiltersToActiveTab() {},
    nextTick() {},
    showToast() {},
    undone: [],
  }
  scope.pushUndoSnapshot = () => scope.undone.push([...scope.cursors.value])
  scope.onAiHighlight = name => scope.resolved.push(name)
  return {
    ...scope,
    ...load(app, ['onHighlightClick', 'highlightForJump', 'setTaskHighlight', 'setRangeCursors', 'applyExploreRange', 'onStatsFilterTimeline',
      'onCorridorJump', 'onCorridorSpotlight'], scope),
  }
}

describe('cursors replaced by a jump to a range', () => {
  it('are kept for Undo, once', () => {
    const t = highlightApp()
    const mine = [3, 9, 20, 30]
    for (const jump of [
      () => t.applyExploreRange({ lo: 1, hi: 5 }),
      () => t.onCorridorJump({ binLo: 1, binHi: 5 }),
      () => t.onCorridorSpotlight({ binLo: 1, binHi: 5, mergeKeys: ['A'] }),
    ]) {
      t.cursors.value = [...mine]
      t.undone.length = 0
      jump()
      assert.deepEqual(t.cursors.value, [1, 5, null, null])
      assert.deepEqual(t.undone, [mine])
      jump()
      assert.deepEqual(t.undone, [mine])
    }
  })
})

describe('task highlight of a jump', () => {
  it('toggles for a click on a name only', () => {
    const t = highlightApp()
    t.onHighlightClick('A')
    assert.equal(t.pinnedHighlightKey.value, 'A')
    t.onHighlightClick('A')
    assert.equal(t.pinnedHighlightKey.value, null)
    for (let i = 0; i < 2; i++) {
      t.highlightForJump('A')
      assert.equal(t.pinnedHighlightKey.value, 'A')
      assert.equal(t.timelineOptions.lockedTaskKey, 'A')
    }
    t.onStatsFilterTimeline({ mergeKeys: ['A'], pairLabel: 'A' })
    assert.equal(t.pinnedHighlightKey.value, 'A')
  })

  it('takes the place of another task, and keeps the segment lock out', () => {
    const t = highlightApp()
    t.onHighlightClick('A')
    t.highlightSegment.value = { task: 'B' }
    t.applyExploreRange({ lo: 1, hi: 5, mk: 'B' })
    assert.equal(t.pinnedHighlightKey.value, 'B')
    assert.equal(t.highlightSegment.value, null)
    t.applyExploreRange({ lo: 1, hi: 5, mk: 'B' })
    assert.equal(t.pinnedHighlightKey.value, 'B')
  })

  it('resolves a label or a core, and leaves the highlight alone without a task', () => {
    const t = highlightApp()
    t.highlightForJump('A')
    t.applyExploreRange({ lo: 1, hi: 5, mk: 'Core_0' })
    t.applyExploreRange({ lo: 1, hi: 5 })
    assert.deepEqual(t.resolved, ['Core_0'])
    assert.equal(t.pinnedHighlightKey.value, 'A')
  })

  it('by name also takes the place of a clicked segment', () => {
    const t = highlightApp()
    const scope = {
      ...t,
      trace: { value: { tasks: ['Runner'], coreNames: ['Core_0'] } },
      resolveTaskKey: (key, names) => names.find(name => name === key),
      resolveCoreKey: (key, names) => names.find(name => name === key),
      persistTimelineViewPrefs() {},
    }
    const { onAiHighlight } = load(app, ['onAiHighlight'], scope)
    for (const [name, pinned] of [['Runner', 'Runner'], ['Core_0', null]]) {
      t.highlightSegment.value = t.timelineOptions.highlightSegment = { task: 'B' }
      onAiHighlight(name)
      assert.equal(t.pinnedHighlightKey.value, pinned)
      assert.equal(t.highlightSegment.value, null)
      assert.equal(t.timelineOptions.highlightSegment, null)
    }
  })

  it('is asked for once by an event, and without a toggle by the buttons', () => {
    const sent = []
    const scope = {
      emit: (...args) => sent.push(args),
      props: { trace: { segByMergeKey: new Map([['A', [{ start: 1, end: 5 }]]]) } },
      taskCoreSelection: { value: { mk: 'A' } },
      applyDemoSections() {},
      HEALTH_BAND_SECTION: { exec: 'exec' },
    }
    const t = load(panel, ['onUxEventClick', 'onTaskCoreHighlight', 'onTaskCoreShowMigrations', 'onTaskHealthClick', 'onLifecycleRowClick'], scope)
    t.onLifecycleRowClick({ mk: 'A', createNs: 3 })
    assert.deepEqual(sent.splice(0), [['segmentJump', 3], ['selectTask', 'A']])
    t.onUxEventClick({ mk: 'A', start: 1, stop: 5, kind: 'exec' })
    assert.deepEqual(sent.map(e => e[0]), ['plotPointActivate', 'exploreRange'])
    assert.equal(sent[1][1].mk, 'A')
    sent.length = 0
    t.onTaskCoreHighlight()
    t.onTaskCoreShowMigrations()
    t.onTaskHealthClick({ mk: 'A' }, 'exec')
    t.onTaskHealthClick({ mk: 'A' }, '')
    assert.deepEqual(sent, [['selectTask', 'A'], ['selectTask', 'A'], ['selectTask', 'A'], ['highlightTask', 'A']])
    assert.match(app, /@select-task="highlightForJump"/)
  })
})

describe('sections opened by a jump', () => {
  function sections() {
    const saved = []
    const scope = {
      parseDemoSectionIds: id => String(id || '').split(',').filter(Boolean),
      SECTION_COLLAPSE_REFS: { exec: { value: true }, queue: { value: true } },
      pinnedSet: { value: new Set() },
      nextTick: async () => {},
      scrollDemoSectionIntoView: async () => {},
      clearSectionFind() {},
      emit: (name, state) => saved.push(state),
      statsHiddenCategories: { value: new Set(['TIMING', 'SYNC']) },
      STATS_SECTION_CATEGORY,
      STATS_PINNABLE_SECTIONS,
      symptomGuideOpen: { value: true },
      symptomSectionId,
      statsBodyRef: { value: null },
    }
    for (const name of ['cores', 'execSlice', 'blocking', 'migration', 'period', 'dispatch', 'irqLatency', 'mutexBlock', 'deadline', 'anomalies', 'response']) {
      scope[`${name}Collapsed`] = { value: true }
    }
    const names = ['applyDemoSections', 'showSectionCategories', 'goToStatsSection', 'goToStatsCategory', 'openSymptom', 'emitCollapsedState', 'snapshotCollapsedState']
    return { saved, hidden: scope.statsHiddenCategories, ...load(panel, names, scope) }
  }

  it('show their category if its pill hides it', async () => {
    const t = sections()
    await t.applyDemoSections({ id: 'exec', expand: false })
    assert.deepEqual([...t.hidden.value], ['TIMING', 'SYNC'])
    await t.goToStatsSection('exec')
    assert.deepEqual([...t.hidden.value], ['SYNC'])
    await t.goToStatsSection('cat:SYNC')
    assert.deepEqual([...t.hidden.value], [])
    for (const card of SYMPTOM_CARDS) {
      const category = STATS_SECTION_CATEGORY[symptomSectionId(card)]
      assert.ok(category, card.id)
      t.hidden.value = new Set([category])
      t.openSymptom(card)
      assert.deepEqual([...t.hidden.value], [], card.id)
    }
  })

  it('are remembered, but not those of the demo', async () => {
    const t = sections()
    await t.applyDemoSections({ id: 'exec', expand: true })
    assert.deepEqual(t.saved, [])
    await t.goToStatsSection('queue')
    assert.deepEqual(t.saved, [{ exec: false, queue: false }])
  })

  it('are remembered from outside the panel, from the symptoms and between sections', () => {
    // Remembered, so it must not close the sections of the user.
    assert.match(source(app, 'openStatsSection'), /remember: true, collapse_others: false, \.\.\.options/)
    assert.match(source(panel, 'openSymptom'), /emitCollapsedState\(\)/)
    const jumps = panel.match(/^ {2}applyDemoSections\(.*$/gm)
    assert.ok(jumps.length >= 6)
    for (const jump of jumps) assert.match(jump, /remember: true/)
  })
})

describe('rows that lead to the timeline', () => {
  it('names the victim of the preemption ranking', () => {
    const run = (name, stop) => ({ kind: 'exec', task: name, mk: name, core: 'Core_0', start: 10, stop })
    const [row] = preemptorRanking(preemptionPairs([
      run('B', 30), { kind: 'block', task: 'A', mk: 'mkA', core: 'Core_0', start: 10, stop: 30 },
    ]))
    const clicks = [...panel.matchAll(/="onUxEventClick\((\{ \.\.\.row\.worst, [^"]*)\)"/g)].map(m => m[1])
    assert.equal(clicks.length, 3)
    const sent = {}
    const { onUxEventClick } = load(panel, ['onUxEventClick'], {
      props: { trace: { segByMergeKey: new Map() } }, emit: (name, data) => { sent[name] = data },
    })
    for (const click of clicks) {
      onUxEventClick(new Function('row', `return (${click})`)(row))
      assert.equal(sent.plotPointActivate.note, 'A — preempt')
      assert.equal(sent.exploreRange.mk, 'mkA')
      assert.equal(sent.exploreRange.lo, 10)
    }
  })

  it('jump to a large TICK gap', () => {
    const row = /<tr\s+v-for="\(g, i\) in sortedTickHealthGaps"[^>]*>/.exec(panel)[0]
    assert.equal(row.match(/emit\('segmentJump', g\.start\)/g).length, 3)
    assert.match(row, /clickable/)
  })
})

describe('Investigate… of Timeline Anomalies', () => {
  const asked = []
  const lastAnomaly = { value: null }
  const statsRange = { value: null }
  const { onInvestigateAnomaly } = load(panel, ['onInvestigateAnomaly'], {
    aiFeatureEnabled: { value: true }, lastAnomaly, statsRange,
    anomalyRows: { value: [{ task: 'top', start: 900, stop: 950 }] },
    emit: (name, { extra }) => asked.push(/task=(\w+)/.exec(extra)[1]),
  })
  const task = () => { onInvestigateAnomaly(); return asked.pop() }

  it('takes the clicked anomaly while the cursor range touches it', () => {
    lastAnomaly.value = { task: 'clicked', start: 100, stop: 200 }
    assert.equal(task(), 'clicked')
    for (const [lo, hi, want] of [[100, 200, 'clicked'], [150, 400, 'clicked'], [201, 400, 'top'], [0, 99, 'top']]) {
      statsRange.value = { lo, hi }
      assert.equal(task(), want, `${lo}-${hi}`)
    }
  })

  it('forgets it with another trace', () => {
    const watcher = /^watch\(\(\) => props\.trace, (\(tr\) => \{[\s\S]*?^\}), \{ immediate: true \}\)$/m.exec(panel)
    assert.ok(watcher)
    lastAnomaly.value = { task: 'clicked', start: 100, stop: 200 }
    new Function('symptomGuideOpen', 'taskCoreSelection', 'lastAnomaly', `return ${watcher[1]}`)({}, {}, lastAnomaly)({})
    assert.equal(lastAnomaly.value, null)
  })
})

describe('Where should I start?', () => {
  it('names the symptom of the top finding', () => {
    const getter = /^const recommendedSymptomId = computed\((\(\) => \{[\s\S]*?^\})\)$/m.exec(panel)
    assert.ok(getter)
    const analysisFindings = { value: [] }
    const symptom = new Function('analysisFindings', 'topFindingsForStart', 'recommendSymptomFromFinding', `return ${getter[1]}`)(
      analysisFindings, topFindingsForStart, recommendSymptomFromFinding)
    assert.equal(symptom(), null)
    const info = { id: 'a', severity: 'info', title: 'Period jitter' }
    analysisFindings.value = [info, { id: 'b', severity: 'warning', title: 'Migration thrashing' }]
    assert.equal(symptom(), 'migration')
    analysisFindings.value = [info]
    assert.equal(symptom(), null)
  })
})

describe('Execution Time chart', () => {
  it('leaves out the slice that is open at the trace end, like the table', () => {
    const { _buildExecPlot } = load(panel, ['_buildExecPlot'], {
      segOpenAtEnd, scopeSuffix: () => '', segFullyInRange: () => true, taskDisplayName: s => s,
      taskColor: () => '#000', formatTime: String,
    })
    const segs = [0, 1000, 2000].map(start => ({ task: 'A', core: 'Core_0', start, end: start + 100 }))
    segs.push({ task: 'A', core: 'Core_0', start: 3000, end: 8000 })
    const trace = { timeMax: 8000, openAtEndTasks: new Set(['A']), segByMergeKey: new Map([['A', segs]]), taskRepr: new Map() }
    assert.ok(segOpenAtEnd(segs[3], trace))
    assert.deepEqual(_buildExecPlot(trace, 'A', null).points.map(p => p.yValue), [100, 100, 100])
  })
})

describe('plot window without samples in the range', () => {
  const none = () => []
  const scope = {
    scopeSuffix: () => ' (C1–C2)',
    taskDisplayName: s => s,
    taskColor: () => '#000',
    coreColor: () => '#000',
    formatTime: String,
    harvestUxEvents: none,
    analyzeResponseTimes: () => ({ events: [] }),
    uxEvents: { value: [] },
    parseIrqLatencyPlotKey: () => ({ core: 'Core_0', irq: 3 }),
    mutexWaitsInRange: none,
    pairMigrations: none,
    pairPlotKey: (a, b) => `${a}|${b}`,
    buildLockBounceNsSet: () => new Set(),
    formatMigrationGapTime: String,
  }
  for (const name of [
    'dispatchLatency', 'interruptLatency', 'switchOverhead', 'concurrencyLevel', 'activationLatency',
    'readyGap', 'idleFragment', 'syncHold', 'mutexWait', 'pairGap', 'pairRate',
  ]) scope[`${name}PlotPoints`] = none
  const builders = [
    ['_buildResponsePlot', 'A'], ['_buildDispatchPlot', 'A'], ['_buildIrqLatencyPlot', 'k'],
    ['_buildSwitchOverheadPlot', 'Core_0'], ['_buildConcurrencyPlot', 2], ['_buildActivationPlot', 'A'],
    ['_buildReadyGapPlot', 'A'], ['_buildIdlePlot', 'Core_0'], ['_buildSyncHoldPlot', 'm'],
    ['_buildMutexWaitPlot', 'A', 'm'], ['_buildPairGapPlot', 'Core_0', 'Core_1'],
    ['_buildPairRatePlot', 'Core_0', 'Core_1'], ['_buildTickDistPlot'],
  ]
  const t = load(panel, [...builders.map(b => b[0]), '_pairHeader'], scope)
  const trace = { segByMergeKey: new Map([['A', [{ start: 0, end: 1 }]]]), taskRepr: new Map(), tickStiTimes: [1, 2], timeScale: 'ns' }

  for (const [name, ...args] of builders) {
    it(`${name} keeps the title`, () => {
      const plot = t[name](trace, ...args, { lo: 100, hi: 200 })
      assert.deepEqual(plot?.points, [])
      assert.match(plot.title, /\S.*\(C1–C2\)$/)
    })
  }

  it('says so in both charts', () => {
    assert.equal(panel.match(/v-if="!plotData \|\| plotData\.points\.length === 0"/g).length, 2)
  })
})

describe('Distribution Explorer', () => {
  it('leaves the task of another trace, not one without samples in the scope', () => {
    const watcher = /^watch\(jitterRows, (\(rows\) => \{[\s\S]*?^\}), \{ immediate: true \}\)$/m.exec(panel)
    assert.ok(watcher)
    const props = { trace: { segByMergeKey: new Map([['A', []], ['B', []]]) } }
    const distribMk = { value: '' }
    const update = new Function('props', 'distribMk', `return ${watcher[1]}`)(props, distribMk)
    update([{ mk: 'A' }, { mk: 'B' }])
    assert.equal(distribMk.value, 'A')
    distribMk.value = 'B'
    update([{ mk: 'A' }])
    assert.equal(distribMk.value, 'B')
    props.trace = { segByMergeKey: new Map([['C', []]]) }
    update([{ mk: 'C' }])
    assert.equal(distribMk.value, 'C')
    props.trace = { segByMergeKey: new Map() }
    update([])
    assert.equal(distribMk.value, '')
  })
})
