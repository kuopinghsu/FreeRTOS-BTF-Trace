/** Dialogs that kept an old state: parts of their scripts, run with Vue and
 *  stand-ins for what they use. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { computed, nextTick, reactive, ref, watch } from 'vue'
import { parse } from 'vue/compiler-sfc'

import * as jumpTime from '../src/utils/jumpTime.js'
import * as migration from '../src/utils/migrationAnalysis.js'
import { commonTimeScale } from '../src/utils/timeFormat.js'
import * as traceCompare from '../src/utils/traceCompare.js'
import * as uxExplore from '../src/utils/uxExplore.js'
import * as nb from '../src/utils/investigationNotebook.js'
import { loadInvestigation, newInvestigation, setConclusion } from '../src/utils/investigationNotebook.js'

const read = name => readFileSync(new URL(`../src/components/${name}`, import.meta.url), 'utf8')
const compare = read('TraceCompareDialog.vue')
const inspector = read('CorridorInspectorDialog.vue')
const chord = read('MiniChordPanel.vue')
const notebook = read('InvestigationNotebookDialog.vue')
const settings = read('SettingsDialog.vue')
const jump = read('JumpToTimeDialog.vue')

/** The source of the text from *start* up to and including *end*. */
function part(text, start, end) {
  const from = text.indexOf(start)
  assert.ok(from >= 0, start)
  const to = text.indexOf(end, from)
  assert.ok(to >= 0, end)
  return text.slice(from, to + end.length)
}

const fn = (text, name) => part(text, `function ${name}(`, '\n}\n')

function run(code, scope, names) {
  return new Function(...Object.keys(scope), `${code}\nreturn { ${names.join(', ')} }`)(...Object.values(scope))
}

/** 20 busy tasks that run alike in both traces, and one with few runs. */
function compareTrace(rareRun) {
  const segments = []
  for (let t = 0; t < 20; t++) {
    for (let i = 0; i < 5; i++) {
      const start = i * 100000 + t * 1000
      segments.push({ task: `Busy${t}[${t}]`, core: 'Core_0', start, end: start + 100 })
    }
  }
  segments.push({ task: 'Rare[99]', core: 'Core_0', start: 50000, end: 50000 + rareRun })
  segments.push({ task: 'Rare[99]', core: 'Core_0', start: 150000, end: 150000 + rareRun })
  segments.sort((a, b) => a.start - b.start)
  const segByMergeKey = new Map()
  for (const s of segments) {
    if (!segByMergeKey.has(s.task)) segByMergeKey.set(s.task, [])
    segByMergeKey.get(s.task).push(s)
  }
  return {
    timeMin: 0, timeMax: 500000, timeScale: 'us',
    tasks: [...segByMergeKey.keys()],
    taskRepr: new Map([...segByMergeKey.keys()].map(k => [k, k])),
    segByMergeKey, segments,
    coreSegs: new Map([['Core_0', segments]]),
    coreNames: ['Core_0'],
    tickStiTimes: [], stiEvents: [], migrations: [],
    syncObjects: new Map(), hasSyncObjectInstrumentation: false,
  }
}

describe('Trace Compare verdict', () => {
  it('counts every task, not only those in the tables', () => {
    const traceA = ref(compareTrace(100))
    const traceB = ref(compareTrace(20000))
    const tabA = ref({ name: 'a.btf' })
    const tabB = ref({ name: 'b.btf' })
    const code = [
      part(compare, 'const summaryRows = computed', '\n'),
      part(compare, '  buildSummaryCompareRows(traceA', '\n'),
      part(compare, 'const SHOWN_ROWS', 'const trendRows').replace('const trendRows', ''),
      part(compare, 'const sharedPatternRows', '\n\n'),
      part(compare, 'const compareDecision', '\n})\n'),
    ].join('\n')
    const t = run(code, {
      ...traceCompare,
      ...uxExplore,
      computed, traceA, traceB, tabA, tabB,
      scopeToCursors: ref(false), deadlines: ref({}),
      divergingBarModel: rows => rows,
    }, ['compareDecision', 'executionRows'])
    assert.equal(t.executionRows.value.length, 15)
    assert.ok(!t.executionRows.value.some(r => r.name.startsWith('Rare')))

    const tables = traceCompare.buildAllCompareTables(
      traceA.value, traceB.value, tabA.value, tabB.value, false, {}, 0)
    const cards = uxExplore.compareSummaryStrip(tables, 4, 'a.btf', 'b.btf').notable.cards
    const shown = t.compareDecision.value
    assert.equal(shown.cards.regressions, cards.regressions)
    assert.equal(shown.cards.improvements, cards.improvements)
    assert.match(shown.mover, /^Rare/)
  })
})

describe('Trace Compare bar charts', () => {
  it('show times in the common unit of the two traces, and percentages without one', () => {
    const activePage = ref('execution')
    const traceB = ref({ ...compareTrace(20000), timeScale: 'ns' })
    const { pairedChart } = run(part(compare, 'const pairedChart = computed', '\n})\n'), {
      ...traceCompare, commonTimeScale, computed, activePage,
      traceA: ref(compareTrace(100)), traceB,
      tabA: ref({ name: 'a.btf' }), tabB: ref({ name: 'b.btf' }),
      scopeToCursors: ref(false), deadlines: ref({}),
    }, ['pairedChart'])
    const chart = () => uxExplore.comparePairedBarsHtml(pairedChart.value.rows, pairedChart.value.options)
    assert.match(chart(), /title="Busy0\[0\]: A 100 µs \u00b7 B 100 ns"/)
    for (const page of ['blocking', 'interArrival', 'mutex']) {
      activePage.value = page
      assert.equal(pairedChart.value.options.timeScale, 'ns', page)
    }
    for (const page of ['top', 'coreUtil']) {
      activePage.value = page
      assert.equal(pairedChart.value.options.timeScale, '', page)
    }
  })
})

describe('Settings, model list', () => {
  const labels = { ollama: 'Ollama', openai: 'OpenAI' }

  function dialog() {
    const aiPreset = ref('ollama')
    let answer
    const scope = {
      activeTab: ref('ai'), aiPreset, activePresetInfo: computed(() => ({ label: labels[aiPreset.value] })),
      aiTesting: ref(false), aiListing: ref(false), aiTestOk: ref(null), aiTestStatus: ref(''),
      aiModelLists: reactive({ ollama: [], openai: [] }), aiModelMenuOpen: ref(false), draft: {},
      normalizeSettings: s => s, resolveAiSettings: () => ({ baseUrl: 'http://x' }),
      aiListModels: () => new Promise((resolve, reject) => { answer = { resolve, reject } }),
    }
    const { onRefreshModels } = run(
      `let aiAbort = null\nasync ${fn(settings, 'onRefreshModels')}`, scope, ['onRefreshModels'])
    /** Press Refresh, choose *preset* while the list is loading, and let it arrive. */
    const refresh = async (preset, end) => {
      const done = onRefreshModels()
      aiPreset.value = preset
      end(answer)
      await done
    }
    return { ...scope, refresh }
  }

  it('stays with the preset it was asked for', async () => {
    const t = dialog()
    await t.refresh('openai', a => a.resolve(['qwen', 'llama3']))
    assert.deepEqual({ ...t.aiModelLists }, { ollama: ['llama3', 'qwen'], openai: [] })
    assert.equal(t.aiModelMenuOpen.value, false)
    assert.equal(t.aiTestStatus.value, '2 model(s) from the Ollama endpoint. Choose that preset to pick one.')
    await t.refresh('ollama', a => a.resolve([]))
    assert.equal(t.aiTestStatus.value, 'The OpenAI endpoint listed no models.')
    await t.refresh('openai', a => a.reject(new Error('no answer')))
    assert.equal(t.aiTestStatus.value, 'Ollama: no answer')

    // The next list belongs to the preset that is shown then.
    await t.refresh('openai', a => a.resolve(['gpt-x']))
    assert.deepEqual(t.aiModelLists.openai, ['gpt-x'])
    assert.equal(t.aiModelMenuOpen.value, true)
  })

  it('does not open over another page of the settings', async () => {
    const t = dialog()
    t.activeTab.value = 'display'
    await t.refresh('ollama', a => a.resolve(['qwen']))
    assert.deepEqual(t.aiModelLists.ollama, ['qwen'])
    assert.equal(t.aiModelMenuOpen.value, false)
  })
})

describe('Jump to Time', () => {
  it('hands on the typed time in the unit of the trace', () => {
    const sent = []
    const text = ref('1.5 s')
    const { onJump } = run(fn(jump, 'onJump'), {
      ...jumpTime, text, error: ref(''), props: { trace: { timeScale: 'us' } },
      emit: (...args) => sent.push(args),
    }, ['onJump'])
    onJump()
    text.value = '1500'
    onJump()
    assert.deepEqual(sent, [['jump', 1_500_000], ['jump', 1500]])
  })
})

describe('Migration Inspector', () => {
  const corridor = (fromCore, toCore, peakBin) => ({ fromCore, toCore, peakBin })

  function inspect() {
    const list = [corridor('Core_0', 'Core_1', 3), corridor('Core_1', 'Core_2', 20)]
    const scope = {
      model: ref({ cores: ['Core_0', 'Core_1', 'Core_2'], corridors: list, allCorridors: list }),
      selectedCorridor: ref(null), selectedTaskMk: ref(null),
      focusCoreIndices: ref([]), highlightBin: ref(3), chosenWindow: ref(null),
      scheduleGridDraw() {},
    }
    const names = ['selectCorridor', 'onChordSelectCore', 'onChordSelectPair', 'onChordSelectCorridor']
    return { ...scope, ...run(names.map(n => fn(inspector, n)).join('\n'), scope, names) }
  }

  it('moves to the peak of a path chosen by two cores', () => {
    const t = inspect()
    t.onChordSelectCore({ coreIndex: 1 })
    t.onChordSelectPair({ coreIndex: 2 })
    assert.deepEqual({ ...t.selectedCorridor.value }, { fromCore: 'Core_1', toCore: 'Core_2' })
    assert.equal(t.highlightBin.value, 20)
    assert.deepEqual([...t.focusCoreIndices.value], [1, 2])
  })

  it('has no time bin for a path without migrations', () => {
    const t = inspect()
    t.onChordSelectCore({ coreIndex: 0 })
    t.onChordSelectPair({ coreIndex: 2 })
    assert.deepEqual({ ...t.selectedCorridor.value }, { fromCore: 'Core_0', toCore: 'Core_2' })
    assert.equal(t.highlightBin.value, -1)
    assert.deepEqual([...t.focusCoreIndices.value], [0, 2])
  })

  /** One path with a migration at every 100. */
  function scopedInspector() {
    const migrations = []
    for (let ns = 100; ns < 6400; ns += 100) {
      migrations.push({ ns, mergeKey: 'Often[1]', fromCore: 'Core_0', toCore: 'Core_1', gapNs: 1 })
    }
    const scope = ref({ lo: 0, hi: 6400 })
    const trace = { timeMin: 0, timeMax: 6400, timeScale: 'us', coreNames: ['Core_0', 'Core_1'], migrations }
    const baseModel = computed(() => migration.buildCorridorInspectorModel(
      trace, scope.value.lo, scope.value.hi, { topPct: 100, timeBins: 32 }))
    const sent = []
    const outer = {
      ...migration, computed, watch, baseModel, model: baseModel, props: { trace }, formatTime: n => `${n} us`,
      selectedCorridor: ref(null), selectedTaskMk: ref(null), focusCoreIndices: ref([]),
      highlightBin: ref(-1), chosenWindow: ref(null), bounceOnly: ref(false),
      resolvedCorridor: computed(() => baseModel.value.allCorridors[0] || null),
      selectedTask: ref(null), scheduleGridDraw() {}, emit: (...args) => sent.push(args),
    }
    const names = ['chosenWindowInScope', 'isCorridorSelected', 'selectCorridor', 'actionWindow',
      'showEvents', 'spotlightCorridor']
    const code = [
      ...names.map(n => fn(inspector, n)),
      part(inspector, 'watch(baseModel, ', '\n})\n'),
      part(inspector, 'const selectedBinRange = computed', '\n})\n'),
      part(inspector, 'const selectedBinLabel = computed', '\n})\n'),
    ].join('\n')
    return { ...outer, scope, sent, ...run(code, outer, [...names, 'selectedBinRange', 'selectedBinLabel']) }
  }

  it('keeps the selected time in another scope', async () => {
    const t = scopedInspector()
    const show = async (lo, hi) => {
      t.scope.value = { lo, hi }
      await nextTick()
    }
    t.selectCorridor(t.baseModel.value.allCorridors[0], 10)
    const label = 'jump:2000–jump:2200 · 2000 us–2200 us · 2 migrations'
    assert.equal(t.selectedBinLabel.value, label)
    await show(1800, 3400)
    assert.deepEqual(t.selectedBinRange.value, { binLo: 2000, binHi: 2200 })
    assert.equal(t.selectedBinLabel.value, label)
    assert.equal(t.highlightBin.value, 6)
    t.showEvents(t.resolvedCorridor.value)
    t.spotlightCorridor(t.resolvedCorridor.value)
    assert.deepEqual(t.sent.map(([, w]) => [w.binLo, w.binHi]), [[2000, 2200], [2000, 2200]])
    // A scope without any part of it: no selected time until it is back.
    await show(3000, 4600)
    assert.equal(t.selectedBinLabel.value, '')
    assert.equal(t.highlightBin.value, -1)
    await show(0, 6400)
    assert.equal(t.selectedBinLabel.value, label)
    assert.equal(t.highlightBin.value, 10)
    t.selectCorridor(t.resolvedCorridor.value, 0)
    assert.deepEqual(t.selectedBinRange.value, { binLo: 0, binHi: 200 })
  })

  it('tells the AI the selected bin without the word of the label above it', () => {
    assert.match(fn(inspector, 'queryAi'), /bin: selectedBinLabel\.value \? \{ label: selectedBinLabel\.value \} : null/)
  })

  it('names the top task of the heatmap cell in its tooltip', () => {
    const often = { label: 'Often[1]', bins: [9, 0, 2] }
    const seldom = { label: 'Seldom[2]', bins: [0, 3, 1] }
    const c = { label: 'c0→c1', tasks: [often, seldom] }
    let hit = null
    const scope = {
      gridHit: () => hit, gridHover: ref(null), hoverBin: ref(-1), hoverRow: ref(-1),
      gridHoverStyle: ref({}), gridCanvasRef: ref(null), scheduleGridDraw() {},
      formatTime: String, props: { trace: { timeScale: 'us' } },
    }
    const { onGridMove } = run(fn(inspector, 'onGridMove'), scope, ['onGridMove'])
    const tip = (bi) => {
      hit = { c, ri: 0, bi, binLo: 0, binHi: 1, count: often.bins[bi] + seldom.bins[bi], bounces: 0, mx: 0, my: 0 }
      onGridMove({})
      return scope.gridHover.value.text
    }
    assert.match(tip(0), /top task: Often\[1\]/)
    assert.match(tip(1), /top task: Seldom\[2\]/)
    assert.match(tip(2), /top task: Often\[1\]/)
  })

  it('watches the size of the heatmap pane that is there now', async () => {
    const seen = new Set()
    class ResizeObserver {
      observe(el) { seen.add(el) }
      disconnect() { seen.clear() }
    }
    const gridScrollRef = ref(null)
    run(`let _ro = null\n${part(inspector, 'watch(gridScrollRef', '\n}, { flush: \'post\' })\n')}`,
      { watch, gridScrollRef, ResizeObserver, scheduleGridDraw() {} }, [])
    for (const pane of ['first', null, 'second']) {
      gridScrollRef.value = pane
      await nextTick()
      assert.deepEqual([...seen], pane ? [pane] : [])
    }
  })

  it('redraws the chord diagram when the pointer changes the ring of a core', async () => {
    const hoverSide = ref('egress')
    let draws = 0
    run(part(chord, 'watch(() => [props.cores, props.grid', '{ deep: true })\n'), {
      watch, hoverSide, props: reactive({ cores: [], grid: [] }),
      viewMode: ref('circle'), hoverCore: ref(2), hoverCorridor: ref(null),
      scheduleDraw() { draws++ },
    }, [])
    hoverSide.value = 'ingress'
    await nextTick()
    assert.equal(draws, 1)
  })

  /** The topology pane with the mouse tests and the matrix painter of the component. */
  function topology(n, grid, size, viewMode) {
    const props = reactive({
      cores: Array.from({ length: n }, (_, i) => `Core_${i}`), grid,
      focusCores: [], focusCorridor: null, directionMode: 'all',
    })
    const names = ['corridorNear', 'matrixCell', 'paintMatrix']
    const code = ['geometry', 'directionHides', 'isDim', 'matrixHit', ...names].map(name => fn(chord, name))
    const outer = {
      ...migration, props, viewMode: ref(viewMode), coreColor: () => 'used',
      wrapRef: ref({ clientWidth: size[0], clientHeight: size[1] }),
      layout: computed(() => migration.buildChordLayout(props.cores, props.grid)), maxCount: ref(7),
      hoverCore: ref(null), hoverSide: ref(null), hoverCorridor: ref(null),
      OUTER_PAD: 36, MATRIX_PAD_L: 36, MATRIX_PAD_T: 64,
    }
    return { props, ...run(code.join('\n'), outer, names) }
  }

  /** The used cells that are painted, as [x, y, width]. */
  function usedCells(t, size) {
    const used = []
    const ctx = {
      save() {}, restore() {}, translate() {}, rotate() {}, fillText() {},
      fillRect(x, y, w) { if (this.fillStyle === 'used') used.push([x, y, w]) },
    }
    t.paintMatrix(ctx, ...size, '#888')
    return used
  }

  it('does not let a path be clicked that Egress Only or Ingress Only hides', () => {
    const size = [400, 400]
    const grid = Array.from({ length: 4 }, (_, i) => Array.from({ length: 4 }, (_, j) => (i === j ? 0 : 5)))
    for (const view of ['circle', 'matrix']) {
      const t = topology(4, grid, size, view)
      const hits = () => {
        const seen = new Set()
        for (let x = 20; x < 390; x += 10) {
          for (let y = 70; y < 390; y += 10) {
            const c = t.corridorNear(x, y)
            if (c) seen.add(`${c.i}${c.j}`)
          }
        }
        return [...seen].sort()
      }
      t.props.focusCores = [0]
      assert.ok(hits().some(c => c[0] !== '0'), view)
      assert.equal(usedCells(t, size).length, 12)
      t.props.directionMode = 'egress'
      assert.deepEqual(hits(), ['01', '02', '03'], view)
      assert.equal(usedCells(t, size).length, 3)
      t.props.directionMode = 'ingress'
      assert.deepEqual(hits(), ['10', '20', '30'], view)
      assert.equal(usedCells(t, size).length, 3)
    }
  })

  it('shows the matrix of 128 cores in full', () => {
    const n = 128
    const size = [305, 418]
    const grid = Array.from({ length: n }, () => Array(n).fill(0))
    grid[0][n - 1] = grid[n - 1][0] = 7
    const t = topology(n, grid, size, 'matrix')
    const cell = t.matrixCell(...size)
    assert.ok(36 + n * cell <= size[0] && 64 + n * cell <= size[1])
    const used = usedCells(t, size)
    assert.deepEqual(used.map(c => c[2]), [3, 3])
    assert.ok(used.every(([x, y, w]) => x + w <= size[0] && y + w <= size[1]))
    const near = (col, row, dx = 0) => t.corridorNear(36 + col * cell + dx, 64 + row * cell)
    assert.deepEqual(near(n - 0.5, 0.5), { i: 0, j: n - 1 })
    assert.equal(near(-0.5, n - 0.5), null)
    // One pixel beside the tiny cell is near enough, the middle is not.
    assert.deepEqual(near(0.5, n - 0.5, 1), { i: n - 1, j: 0 })
    assert.equal(near(40, 60), null)
  })
})

describe('Investigation Notebook', () => {
  function conclusionBox(inv) {
    const props = reactive({ investigation: inv })
    const view = reactive({ step: 'conclusion', draftConclusion: inv.conclusion || '' })
    const commits = []
    const t = run(part(notebook, 'watch(() => String(inv.value.conclusion', '\n}\n'), {
      watch, view, props, setConclusion,
      inv: computed(() => loadInvestigation(props.investigation)),
      commit(next) { commits.push(next.conclusion); props.investigation = next },
    }, ['commitConclusionDraft'])
    return { ...t, props, view, commits }
  }

  it('shows an imported or undone conclusion and does not write the old text back', async () => {
    const empty = newInvestigation({ title: 'Q' })
    const t = conclusionBox(empty)
    t.props.investigation = setConclusion(empty, 'imported')
    await nextTick()
    assert.equal(t.view.draftConclusion, 'imported')
    t.commitConclusionDraft()
    assert.deepEqual(t.commits, [])

    t.view.draftConclusion = 'typed'
    t.commitConclusionDraft()
    assert.deepEqual(t.commits, ['typed'])
    await nextTick()
    t.props.investigation = setConclusion(empty, 'imported') // Undo
    await nextTick()
    t.commitConclusionDraft()
    assert.deepEqual(t.commits, ['typed'])
    assert.equal(t.view.draftConclusion, 'imported')
  })

  it('takes a title other than the trace name for a recorded question', () => {
    const code = part(notebook, 'const investigationHasRecords', 'questionRecorded.value)\n')
    const has = (title, file = 'a.btf') => run(code, {
      computed, props: { traceFileName: 'a.btf' },
      inv: ref(newInvestigation({ title, traceIdentity: { file } })),
    }, ['investigationHasContent']).investigationHasContent.value
    assert.equal(has('Why is Task A late?'), true)
    assert.equal(has('a.btf'), false)
    assert.equal(has(''), false)
    // Opened again under another name.
    assert.equal(has('old.btf', 'old.btf'), false)
  })

  const evidence = (inv, ...titles) => titles.reduce(
    (out, title) => nb.addBookmark(out, { type: 'supporting', title }), inv)
  const trace = {
    segments: [{}], stiEvents: [], tasks: ['Runner'], coreNames: ['Core_0'], timeScale: 'us', timeMin: 0, timeMax: 1000,
  }
  const findings = [
    { rule_id: 'R1', severity: 'warning', title: 'Loud' }, { rule_id: 'R2', severity: 'info', title: 'Quiet' }]

  /** The state of the dialog and what changes the question or the whole notebook. */
  function dialog(inv) {
    const props = reactive({ investigation: inv, findings, trace, traceFileName: 'a.btf' })
    const alerts = []
    const collaborations = []
    const outer = {
      ...nb, computed, watch, ref, props,
      view: reactive({ step: 'question', selectedEvidenceIds: [], expandedCardIds: [], draftQuestion: '', draftConclusion: '' }),
      questionEditing: ref(false), selectedFindingId: ref(''),
      window: { alert: text => alerts.push(text), confirm: () => true },
      emit(name, value) {
        if (name === 'update') props.investigation = value
        if (name === 'collaborate') collaborations.push(value)
      },
      goToStep(step) { outer.view.step = step },
    }
    const names = ['collaborate', 'typedQuestion', 'startEditQuestion', 'saveEditedQuestion', 'startInvestigation',
      'startNewInvestigation', 'onImportFile']
    const code = [
      part(notebook, 'const inv = computed', '\n})\n'),
      part(notebook, 'const findingOptions = computed', 'const brokenIds').replace('const brokenIds', ''),
      part(notebook, 'const investigationHasRecords', 'questionRecorded.value)\n'),
      part(notebook, 'watch(() => String(inv.value.title', '\n})\n'),
      ...['commit', 'withChosenFinding', ...names.slice(0, -1)].map(name => fn(notebook, name)),
      `async ${fn(notebook, 'onImportFile')}`,
    ].join('\n')
    const t = run(code, outer, [...names, 'broken'])
    return {
      ...outer, ...t, alerts, collaborations,
      importText: text => t.onImportFile({ target: { files: [{ text: async () => text }] } }),
    }
  }

  it('adds the finding chosen while a question is edited, once', () => {
    const t = dialog(evidence(newInvestigation({ title: 'Q' }), 'E one'))
    for (let i = 0; i < 2; i++) {
      t.view.step = 'question'
      t.startEditQuestion()
      t.selectedFindingId.value = 'R2'
      t.view.draftQuestion = 'Why late?'
      t.saveEditedQuestion()
      assert.equal(t.props.investigation.title, 'Why late?')
      assert.deepEqual(t.props.investigation.bookmarks.map(b => b.title), ['E one', 'Quiet'])
      assert.equal(t.view.step, i ? 'question' : 'evidence')
      assert.equal(t.selectedFindingId.value, '')
    }
    const fresh = dialog(newInvestigation({ title: 'a.btf' }))
    fresh.selectedFindingId.value = 'R1'
    fresh.view.draftQuestion = 'Why?'
    fresh.startInvestigation()
    assert.deepEqual(fresh.props.investigation.bookmarks.map(b => b.title), ['Loud'])
  })

  it('shows the question that Undo or History brings back', async () => {
    const mine = evidence(newInvestigation({ title: 'Why late?' }), 'E one')
    const t = dialog(mine)
    const box = () => [t.questionEditing.value, t.view.draftQuestion]
    t.startNewInvestigation()
    await nextTick()
    assert.deepEqual(box(), [true, ''])
    t.props.investigation = mine // Undo
    await nextTick()
    assert.deepEqual(box(), [false, 'Why late?'])
    // An open box does not keep the old wording.
    t.startEditQuestion()
    t.props.investigation = loadInvestigation({ ...mine, title: 'Why slow?' })
    await nextTick()
    assert.deepEqual(box(), [false, 'Why slow?'])
    // The name of the trace is no question.
    t.props.investigation = newInvestigation({ title: 'a.btf' })
    await nextTick()
    assert.deepEqual(box(), [true, ''])
  })

  it('shows no request as running that has failed', () => {
    const text = /\{\{ (.*?aiRequestState\.status\) \|\| 'Ask for a review.*?) \}\}/.exec(notebook)[1]
    const shown = aiRequestState => new Function('props', `return ${text}`)({ aiRequestState })
    assert.match(shown({ status: 'Waiting for X…', error: 'HTTP 500' }), /^Ask for a review/)
    assert.equal(shown({ status: 'Stopped.', error: '' }), 'Stopped.')
  })

  it('has the question refined that is being typed', () => {
    const t = dialog(newInvestigation({ title: 'a.btf' }))
    t.view.draftQuestion = ' Why late? '
    assert.equal(t.typedQuestion(), 'Why late?')
    t.startInvestigation()
    assert.equal(t.typedQuestion(), '') // the recorded one is shown
    assert.match(notebook, /collaborate\('refine_question', \{ question: typedQuestion\(\) \}\)/)
  })

  it('keeps its content when a wrong file is imported', async () => {
    const mine = evidence(newInvestigation({ title: 'Mine' }), 'E one')
    const t = dialog(mine)
    for (const text of ['{oops', '{"cursors": [1]}']) await t.importText(text)
    assert.deepEqual(nb.dumpInvestigation(t.props.investigation), nb.dumpInvestigation(mine))
    assert.equal(t.alerts.length, 2)
    assert.match(t.alerts[0], /^Could not import:\nThe file is damaged or not JSON/)
    t.startEditQuestion()
    await t.importText(nb.dumpInvestigation(evidence(newInvestigation({ title: 'Other' }), 'E two')))
    assert.equal(t.props.investigation.title, 'Other')
    assert.equal(t.view.draftQuestion, 'Other')
    assert.equal(t.alerts.length, 2)
  })

  it('selects no evidence that is gone', async () => {
    const one = evidence(newInvestigation({ title: 'Q' }), 'E one')
    const two = evidence(one, 'E two')
    const ids = two.bookmarks.map(b => b.id)
    const t = dialog(two)
    t.view.selectedEvidenceIds = [...ids]
    t.view.expandedCardIds = [ids[1]]
    t.props.investigation = one // Undo
    await nextTick()
    assert.deepEqual([...t.view.selectedEvidenceIds], [ids[0]])
    assert.deepEqual([...t.view.expandedCardIds], [])
  })

  it('marks an investigation of another trace', async () => {
    const ident = nb.traceIdentity(trace, 'a.btf')
    const t = dialog(newInvestigation({ title: 'Q', traceIdentity: ident, analysisRange: { start: 1, end: 2 } }))
    assert.equal(t.broken.value.stale_trace, false)
    t.startNewInvestigation()
    assert.deepEqual(t.props.investigation.analysis_range, { start: 1, end: 2 })
    await t.importText(nb.dumpInvestigation(newInvestigation({
      title: 'Theirs', traceIdentity: { ...ident, hash: '00000000' }, analysisRange: { start: 1, end: 2 } })))
    assert.equal(t.broken.value.stale_trace, true)
    // A new one is about the trace that is open.
    t.startNewInvestigation()
    assert.equal(t.broken.value.stale_trace, false)
    assert.equal(t.props.investigation.analysis_range, null)
  })

  it('shows the active filter', () => {
    const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
    assert.match(part(app, '<InvestigationNotebookDialog', '/>'), /:filter-label="activeFilterSummaryLabel \|\| ''"/)
    assert.match(notebook, /Filters: \{\{ props\.filterLabel \|\| 'None' \}\}/)
    assert.match(notebook, /\{\{ props\.filterLabel \|\| 'None active' \}\}/)
  })

  it('does not ask about evidence while the AI is busy', () => {
    const at = notebook.indexOf('buildAskAboutEvidencePrompt(it) })"')
    const button = notebook.slice(notebook.lastIndexOf('<button', at), at)
    assert.match(button, /:disabled="props\.aiRequestState\.busy"/)
  })

  it('gives the snapshots of History rows of their own below the header', () => {
    const { descriptor } = parse(notebook)
    const classOf = node => (node.props || []).find(p => p.name === 'class' && p.value)?.value.content
    const parentOf = (node, cls) => {
      for (const child of node.children || []) {
        if (classOf(child) === cls) return node
        const found = parentOf(child, cls)
        if (found) return found
      }
      return null
    }
    assert.equal(classOf(parentOf(descriptor.template.ast, 'nb-history')), 'nb-shell')
    const css = part(notebook, '.nb-history {', '}')
    assert.match(css, /flex-wrap: wrap/)
    assert.match(css, /overflow-y: auto/)
  })
})
