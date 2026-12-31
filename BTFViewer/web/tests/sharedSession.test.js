/** Tabs, saved sessions and the trace cache with several browser tabs. */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { beforeEach, describe, it } from 'node:test'

import { useTraceTabs } from '../src/composables/useTraceTabs.js'
import { buildSessionSnapshot, loadSession, saveSession, sessionForTraceEditor, sessionTabs, takeTabState } from '../src/utils/sessionStore.js'
import { loadSettings, saveSettings } from '../src/utils/settingsStore.js'
import { traceKey } from '../src/utils/traceKey.js'
import { buildWorkspaceBlob } from '../src/utils/workspace.js'

/** Web Storage as a plain object whose keys are its entries. */
function fakeStorage() {
  const methods = {
    getItem(k) { return Object.hasOwn(this, k) ? this[k] : null },
    setItem(k, v) { this[k] = String(v) },
    removeItem(k) { delete this[k] },
  }
  return Object.create(methods)
}

beforeEach(() => { globalThis.localStorage = fakeStorage() })

const options = { viewMode: 'task', orientation: 'h', showGrid: true, showSti: true, showCpuLoad: true, darkMode: true }
const tabOf = (key, marks = []) => ({
  id: key, key, name: key.split('|')[0], trace: {}, marks, cursors: [null], markNextId: marks.length + 1,
  timelineViewport: { timeStart: 0, timeEnd: 9, scrollY: 0, scrollX: 0, canvasW: 1, canvasH: 1 },
})
const mark = (ns) => ({ id: 1, ns, label: `m${ns}`, type: 'bookmark' })
const snapshot = (tabs, more = {}) => buildSessionSnapshot({ timelineOptions: options, layout: null, tabs, activeTabId: null, ...more })
const savedMarks = (key) => loadSession().tabStateByTraceName[key].marks.map(m => m.ns)

describe('Eclipse trace editors, which share one session', () => {
  it('open only their own trace, and find its marks again', () => {
    saveSession(snapshot([tabOf('a.btf|1', [mark(3)])], { aiCase: { messages: [1] }, findingsTriage: { reviewed: ['x'] } }))
    const start = sessionForTraceEditor(loadSession())
    assert.deepEqual(sessionTabs(start), [])
    assert.equal(start.activeTabKey, null)
    assert.equal(start.aiCase, null)
    assert.equal(start.findingsTriage, null)
    assert.equal(start.timelineOptions.darkMode, true)
    assert.equal(takeTabState('a.btf|1', 'a.btf').marks[0].ns, 3)

    // Saving the second editor leaves the marks and the AI case of the first.
    saveSession(snapshot([tabOf('b.btf|2', [mark(8)])]), start)
    assert.deepEqual(savedMarks('a.btf|1'), [3])
    assert.deepEqual(savedMarks('b.btf|2'), [8])
    assert.deepEqual(loadSession().aiCase, { messages: [1] })
    assert.equal(sessionForTraceEditor(null), null)
  })
})

describe('traces with the same file name', () => {
  it('get a tab each', () => {
    const { openTab, tabs, activeTab } = useTraceTabs()
    const [one, two] = [traceKey('trace.btf', '#a\n1,x'), traceKey('trace.btf', '#a\n2,x')]
    assert.notEqual(one, two)
    const first = openTab('trace.btf', one)
    openTab('trace.btf', two)
    assert.deepEqual(tabs.value.map(t => t.name), ['trace.btf', 'trace (2).btf'])
    openTab('trace.btf', one)
    assert.equal(activeTab.value.id, first.id)
    assert.equal(tabs.value.length, 2)
  })

  it('tells long texts apart', () => {
    const text = Array.from({ length: 300_000 }, (_, i) => `${i * 7},Core_0,0,T,A,0,resume,`).join('\n')
    assert.equal(traceKey('t', text), traceKey('t', text))
    assert.notEqual(traceKey('t', text), traceKey('t', text.replaceAll('Core_0', 'Core_1')))
  })

  it('hands marks that were saved by name to the first of them', () => {
    localStorage.setItem('btf-viewer-session-v2', JSON.stringify({
      openTabNames: ['t.btf'], activeTabName: 't.btf', tabStateByTraceName: { 't.btf': { marks: [mark(5)] } },
    }))
    assert.deepEqual(sessionTabs(loadSession()), [{ key: 't.btf', name: 't.btf' }])
    assert.equal(takeTabState('t.btf|1', 't.btf').marks[0].ns, 5)
    assert.equal(takeTabState('t.btf|2', 't.btf'), null)
    assert.equal(takeTabState('t.btf|1', 't.btf').marks[0].ns, 5)
  })
})

describe('two windows on one storage', () => {
  it('keep the marks of each other', () => {
    saveSession(snapshot([tabOf('a|1'), tabOf('b|1')]))
    const start = loadSession()
    // Window 1 marks trace a; window 2 has a open too, and marks trace b.
    saveSession(snapshot([tabOf('a|1', [mark(1)])]), start)
    const second = snapshot([tabOf('a|1'), tabOf('b|1', [mark(2)])], { timelineOptions: { ...options, darkMode: false } })
    const merged = saveSession(second, start)
    assert.deepEqual([savedMarks('a|1'), savedMarks('b|1')], [[1], [2]])
    assert.equal(merged.timelineOptions.darkMode, false)
    // Later saves of window 2 still leave window 1's marks alone.
    saveSession(snapshot([tabOf('a|1'), tabOf('b|1')], { timelineOptions: options }), second)
    assert.deepEqual([savedMarks('a|1'), savedMarks('b|1')], [[1], []])
  })

  it('keep the AI case of each other', () => {
    const start = saveSession(snapshot([tabOf('a|1')]))
    saveSession(snapshot([tabOf('a|1')], { aiCase: { messages: [1] } }), start)
    const second = snapshot([tabOf('a|1', [mark(3)])])
    assert.deepEqual(saveSession(second, start).aiCase, { messages: [1] })
    assert.equal(saveSession(second, { ...second, aiCase: { messages: [1] } }).aiCase, null)
  })

  it('keep the settings of each other', () => {
    const mine = loadSettings()
    saveSettings(mine)
    localStorage.setItem('other', '')
    const key = Object.keys(localStorage).find(k => k !== 'other')
    const theirs = JSON.parse(localStorage.getItem(key))
    localStorage.setItem(key, JSON.stringify({ ...theirs, uiFontSize: theirs.uiFontSize + 1 }))
    saveSettings({ ...mine, maxCursors: mine.maxCursors + 1 })
    const now = loadSettings()
    assert.deepEqual([now.uiFontSize, now.maxCursors], [mine.uiFontSize + 1, mine.maxCursors + 1])
  })

  it('forget the traces used longest ago', () => {
    for (let i = 0; i < 80; i++) saveSession(snapshot([tabOf(`t${i}|1`), tabOf('kept|1', [mark(4)])]))
    const keys = Object.keys(loadSession().tabStateByTraceName)
    assert.equal(keys.length, 64)
    assert.ok(keys.includes('kept|1') && keys.includes('t79|1') && !keys.includes('t0|1'))
  })
})

describe('the open traces of a browser tab', () => {
  /** A page: its own copy of the module, and what the browser does to it. */
  async function page(session) {
    const on = {}
    globalThis.sessionStorage = session
    globalThis.window = { addEventListener: (type, fn) => { on[type] = fn } }
    const mod = await import(`../src/utils/windowSession.js?${Math.random()}`)
    return { ...mod, hide: () => { globalThis.sessionStorage = session; on.pagehide() } }
  }
  const open = (...keys) => ({ openTabs: keys.map(key => ({ key, name: key })), activeTabKey: keys[0] })

  it('survive a reload, and count as used in the other tabs', async () => {
    const [session1, session2] = [fakeStorage(), fakeStorage()]
    const first = await page(session1)
    assert.equal(first.takeWindowSession(), null)
    first.saveWindowSession(open('a', 'b'))
    const second = await page(session2)
    assert.equal(second.takeWindowSession(), null)
    second.saveWindowSession(open('c'))
    assert.deepEqual([...second.tracesInUse()].sort(), ['a', 'b', 'c'])

    first.hide()
    assert.deepEqual([...second.tracesInUse()].sort(), ['a', 'b', 'c'])
    const again = await page(session1)
    assert.deepEqual(again.takeWindowSession().openTabs, open('a', 'b').openTabs)
    // A copy of the browser tab, made while it is open, is a window of its own.
    const copy = await page(Object.assign(fakeStorage(), session1))
    assert.equal(copy.takeWindowSession(), null)
  })

  it('are given up some time after it was closed', async () => {
    const first = await page(fakeStorage())
    first.takeWindowSession()
    first.saveWindowSession(open('a'))
    first.hide()
    const second = await page(fakeStorage())
    second.takeWindowSession()
    second.saveWindowSession(open('c'))
    assert.deepEqual([...second.tracesInUse(Date.now() + 3_600_000)], ['c'])
  })
})

describe('saving a workspace', () => {
  it('works in every time zone', () => {
    const script = "import('./src/utils/workspace.js').then(({ buildWorkspaceBlob: b }) => "
      + "console.log(Buffer.from(b({ traceBytes: new Uint8Array(9), created: 'x', modified: 'x' }).blob).toString('hex')))"
    const zip = ['UTC', 'America/New_York', 'America/Los_Angeles', 'Asia/Taipei', 'Pacific/Kiritimati']
      .map(TZ => execFileSync(process.execPath, ['-e', script], { cwd: new URL('..', import.meta.url), env: { ...process.env, TZ } }).toString())
    assert.ok(zip[0].startsWith('504b'))
    assert.equal(new Set(zip).size, 1)
  })

  it('says so when the package could not be opened again', () => {
    assert.throws(() => buildWorkspaceBlob({ traceBytes: { length: 600 * 1024 * 1024 } }), /would hold 600 MB, and no more than 512 MB/)
  })
})
