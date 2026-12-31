/**
 * Measurements: a Ctrl+drag stays on the timeline until it is deleted. They
 * live in the list of marks, next to bookmarks and annotations.
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import process from 'node:process'
import { describe, it } from 'node:test'
import { readFileSync } from 'node:fs'

import {
  drawMeasurements, layoutMeasurements, measureRowAt, measureRowCenter, measureRowKey,
  measurementAt, movedMeasureRow, movedMeasurement,
} from '../src/renderer/measurements.js'
import { InteractionHandler } from '../src/renderer/InteractionHandler.js'
import {
  RULER_H, RULER_W, buildColumnLayout, buildRowLayout, drawMarksHorizontal, findNearestMark,
  rowBandHeight,
} from '../src/renderer/TimelineRenderer.js'
import { renderToSvg } from '../src/renderer/SvgExporter.js'
import { parseBtf } from '../src/parser/btfParser.js'
import { markKind, sanitizeMark } from '../src/utils/marks.js'
import { marksFromCsv, marksToCsv } from '../src/utils/marksCsv.js'
import { applyPortableSession, buildPortableSession, parsePortableSession } from '../src/utils/sessionPortable.js'
import { createUndoStack } from '../src/utils/undoStack.js'
import { createMockCanvas } from './mockCanvas.js'

const BTF = `#version 2.2.0
#timeScale ns
0,Core_0,0,T,[0/1]Alpha[1],0,resume
100,Core_0,0,T,[0/1]Alpha[1],0,preempt
100,Core_1,0,T,[1/2]Beta[2],0,resume
400,Core_1,0,T,[1/2]Beta[2],0,preempt
400,Core_0,0,T,[0/1]Alpha[1],0,resume
1000,Core_0,0,T,[0/1]Alpha[1],0,preempt
`
const trace = await parseBtf(BTF)
const M = { id: 7, ns: 100, end: 400, label: 'wake, "late"', type: 'measurement', row: '' }

function view(over = {}) {
  const { rows } = buildRowLayout(trace, 'task', new Set(), 0)
  return {
    vertical: false, rows, trace, rowOffset: RULER_H, timeStart: 0, pxPerNs: 1,
    timeOffset: 0, viewLo: 0, viewHi: 1000, orthLo: RULER_H, decimals: 3,
    textWidth: t => t.length * 7, ...over,
  }
}

describe('row of a measurement', () => {
  const all = new Set(trace.coreNames)
  const taskRows = buildRowLayout(trace, 'task', new Set(), 0).rows
  const coreRows = buildRowLayout(trace, 'core', all, 0).rows

  it('is the nearest row', () => {
    assert.equal(measureRowAt(taskRows, taskRows[1].y + 3, false), measureRowKey(taskRows[1]))
    assert.equal(measureRowAt(taskRows, -100, false), measureRowKey(taskRows[0]))
    assert.equal(measureRowAt(taskRows, 1e6, false), measureRowKey(taskRows.at(-1)))
    assert.equal(measureRowAt([], 5, false), '')
    const { cols } = buildColumnLayout(trace, 'task', new Set(), 0)
    assert.equal(measureRowAt(cols, RULER_W + 1, true), measureRowKey(cols[0]))
  })

  it('is found again in the other view, or with its core collapsed', () => {
    const sub = coreRows.find(r => r.type === 'core-task')
    const key = measureRowKey(sub)
    assert.match(key, /^sub:Core_\d:\w+\[\d\]/)
    assert.doesNotMatch(key, /\0/)
    const name = key.split(':').slice(2).join(':')
    const inTask = measureRowCenter(key, taskRows, trace, false)
    assert.equal(inTask, measureRowCenter(`task:${name}`, taskRows, trace, false))
    assert.notEqual(inTask, null)
    const opened = measureRowCenter(key, coreRows, trace, false)
    assert.equal(opened, sub.y + rowBandHeight(sub) / 2)
    assert.equal(measureRowCenter(`task:${name}`, coreRows, trace, false), opened)
    const closed = buildRowLayout(trace, 'core', new Set(), 0).rows
    assert.equal(measureRowCenter(key, closed, trace, false),
      measureRowCenter(`core:${sub.coreKey}`, closed, trace, false))
    assert.equal(measureRowCenter('core:Core_0', taskRows, trace, false), null)
  })
})

describe('layoutMeasurements', () => {
  const row = measureRowKey(view().rows[1])

  it('puts the badge on the line, or beside a short one', () => {
    const [long] = layoutMeasurements([{ ...M, label: '', row }], view())
    assert.equal(long.text, 'Δ 300.000 ns')
    assert.ok(long.x > long.lo && long.x + long.w < long.hi)
    const [short] = layoutMeasurements([{ ...M, end: 110, row }], view())
    assert.ok(short.x > short.hi)
    const [atEdge] = layoutMeasurements([{ ...M, ns: 980, end: 999, row }], view())
    assert.ok(atEdge.x + atEdge.w < atEdge.lo)
  })

  it('keeps the badge on the visible part and leaves out what is not in view', () => {
    const v = view({ timeStart: 0, pxPerNs: 100, viewHi: 1000 })
    const [s] = layoutMeasurements([{ ...M, ns: 0, end: 900, row }], v)
    assert.ok(s.x >= 0 && s.x + s.w <= 1000)
    assert.ok(s.b <= 1050)
    assert.deepEqual(layoutMeasurements([{ ...M, ns: 500, end: 900, row }], v), [])
  })

  it('moves those aside that would cover each other', () => {
    const a = { ...M, id: 1, row }
    const b = { ...M, id: 2, end: 200, row }
    const ys = layoutMeasurements([a, b], view()).map(s => s.orth)
    assert.equal(new Set(ys).size, 2)
    const apart = { ...M, id: 3, ns: 800, end: 990, row }
    const same = layoutMeasurements([a, apart], view()).map(s => s.orth)
    assert.equal(new Set(same).size, 1)
  })

  it('keeps the badges of neighbouring columns apart', () => {
    const { cols } = buildColumnLayout(trace, 'task', new Set(), 0)
    const items = cols.slice(0, 2).map((c, id) => ({ ...M, id, row: measureRowKey(c) }))
    const [a, b] = layoutMeasurements(items, view({
      vertical: true, rows: cols, rowOffset: 0, viewHi: 600, orthLo: RULER_W,
    }))
    assert.ok(a.x + a.w > b.x, 'wider than the columns')
    assert.ok(Math.abs(a.y - b.y) >= a.h)
    assert.deepEqual([a.lo, a.hi], [b.lo, b.hi])
  })

  it('ends when badges meet near a power of two, where the sum is rounded', () => {
    // In a process of its own, so that a loop without an end fails and does not hang.
    const url = name => JSON.stringify(new URL(`../src/renderer/${name}`, import.meta.url).href)
    const out = execFileSync(process.execPath, ['--input-type=module', '-e', `
      import { layoutMeasurements } from ${url('measurements.js')}
      const items = [1, 2, 3].map(id => ({ id, ns: 0, end: 30, label: '', row: 'task:A' }))
      for (let i = 0; i < 3000; i++) {
        const tops = layoutMeasurements(items, {
          vertical: true, rows: [{ type: 'task', key: 'A', x: 60, colWidth: 26 }], trace: { timeScale: 'ns' },
          rowOffset: 0, timeStart: 0, pxPerNs: 1, timeOffset: 960 + i * 0.01677,
          viewLo: 0, viewHi: 5000, orthLo: 60, decimals: 3, textWidth: t => t.length * 7,
        }).map(s => s.y).sort((a, b) => a - b)
        if (tops.some((y, k) => k && y - tops[k - 1] < 18 - 1e-6)) throw new Error('badges overlap')
      }
      console.log('done')`], { timeout: 60_000, encoding: 'utf8' })
    assert.equal(out.trim(), 'done')
  })

  it('still draws one whose row is not shown, at the top of the rows', () => {
    const [s] = layoutMeasurements([{ ...M, row: 'task:gone' }], view())
    assert.ok(s.y >= RULER_H && s.y < RULER_H + 10)
  })

  it('draws inside the rows area', () => {
    const { ctx, log } = createMockCanvas()
    const shapes = layoutMeasurements([{ ...M, row }], view())
    drawMeasurements(ctx, shapes, { vertical: false, clip: [0, RULER_H, 1000, 500] })
    assert.equal(log.fillTexts.length, 1)
    assert.equal(log.save, log.restore)
  })
})

describe('Ctrl+drag', () => {
  function setup() {
    const listeners = {}
    const canvas = {
      style: {},
      addEventListener(type, fn) { listeners[type] = fn },
      removeEventListener() {},
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }),
    }
    const ended = []
    const handler = new InteractionHandler(canvas, {
      getTrace: () => ({ timeMin: 0, timeMax: 700, timeScale: 'ns', tasks: [] }),
      getViewport: () => ({ timeStart: 0, timeEnd: 800, canvasW: 800, canvasH: 600, scrollY: 0 }),
      getOptions: () => ({ orientation: 'h' }),
      onMeasureEnd: kept => ended.push(kept),
    })
    const fire = (type, x, more = {}) => listeners[type]({
      button: 0, ctrlKey: true, clientX: x, clientY: RULER_H + 40, preventDefault() {}, ...more,
    })
    return { handler, fire, ended }
  }

  it('keeps the measurement when the mouse is released', () => {
    const { handler, fire, ended } = setup()
    fire('mousedown', 300)
    fire('mousemove', 120)
    fire('mouseup', 120)
    assert.deepEqual(ended, [{ t0: 300, t1: 120 }])
    assert.equal(handler._measureDragging, false)
    handler.destroy()
  })

  it('keeps nothing after a click, or when Ctrl is released first', () => {
    const { handler, fire, ended } = setup()
    fire('mousedown', 300)
    fire('mouseup', 302)
    fire('mousedown', 300)
    handler._onKeyUp({ key: 'Control' })
    fire('mouseup', 500)
    assert.deepEqual(ended, [null, null])
    handler.destroy()
  })

  it('goes on outside the canvas, but not beyond the trace', () => {
    const { handler, fire, ended } = setup()
    fire('mousedown', 300)
    fire('mouseleave', 900)
    assert.equal(handler._measureDragging, true)
    handler._onMeasureOutside({ type: 'mouseup', clientX: 900, clientY: 50 })
    assert.deepEqual(ended, [{ t0: 300, t1: 700 }])
    handler.destroy()
  })
})

describe('moving a kept measurement', () => {
  const at = { ns: 100, end: 400 }

  it('finds its ends, its line and its badge', () => {
    for (const vertical of [false, true]) {
      const [s] = layoutMeasurements([{ ...M, label: '' }], view({ vertical }))
      const part = (t, o) => measurementAt([s], ...(vertical ? [o, t] : [t, o]), vertical)?.part
      assert.deepEqual([part(s.lo, s.orth), part(s.hi, s.orth), part(s.lo + 20, s.orth)], ['start', 'end', 'body'])
      assert.equal(measurementAt([s], s.x + 1, s.y + 1, vertical).item.id, M.id)
      assert.equal(part(s.lo + 20, s.orth + 60), undefined)
    }
    // The middle of a short line still moves all of it.
    const [s] = layoutMeasurements([{ ...M, end: 112 }], view())
    assert.deepEqual([100, 106, 112].map(t => measurementAt([s], t, s.orth, false).part), ['start', 'body', 'end'])
  })

  it('keeps its length and stays inside the trace', () => {
    assert.deepEqual(movedMeasurement(at, 'body', 50.4, 0, 1000), { ns: 150, end: 450 })
    assert.deepEqual(movedMeasurement(at, 'body', -500, 0, 1000), { ns: 0, end: 300 })
    assert.deepEqual(movedMeasurement(at, 'body', 5000, 0, 1000), { ns: 700, end: 1000 })
    assert.deepEqual(movedMeasurement(at, 'body', 50, 0, 1000, () => 200), { ns: 200, end: 500 })
  })

  it('moves one end, also past the other one', () => {
    assert.deepEqual(movedMeasurement(at, 'end', 50, 0, 1000), { ns: 100, end: 450 })
    assert.deepEqual(movedMeasurement(at, 'start', 500, 0, 1000), { ns: 400, end: 600 })
    assert.deepEqual(movedMeasurement(at, 'end', -300, 0, 1000), { ns: 100, end: 101 })
    assert.deepEqual(movedMeasurement(at, 'end', 9000, 0, 1000, t => t), { ns: 100, end: 1000 })
  })

  it('goes as many rows on as the pointer', () => {
    const { rows } = buildRowLayout(trace, 'task', new Set(), 0)
    const [a, b] = rows
    const move = (key, from, to) => movedMeasureRow(key, rows, trace, false, from, to)
    assert.equal(move(measureRowKey(a), a.y + 1, a.y + 4), measureRowKey(a))
    assert.equal(move(measureRowKey(a), a.y + 1, b.y + 1), measureRowKey(b))
    assert.equal(move(measureRowKey(a), b.y + 1, a.y + 1), measureRowKey(a), 'there is no row above')
    assert.equal(move('interval:9', a.y + 1, b.y + 1), measureRowKey(b), 'its own is not shown')
    assert.equal(move('interval:9', a.y + 1, a.y + 2), 'interval:9')
  })

  function setup(part = 'body') {
    const listeners = {}
    const canvas = {
      style: {},
      addEventListener(type, fn) { listeners[type] = fn },
      removeEventListener() {},
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }),
    }
    const log = { moved: [], undo: 0, cursors: [], hover: 'a segment' }
    const item = { ...M, row: 'task:a' }
    const handler = new InteractionHandler(canvas, {
      getTrace: () => ({ ...trace, timeMax: 700 }),
      getViewport: () => ({ timeStart: 0, timeEnd: 800, canvasW: 800, canvasH: 600, scrollY: 0 }),
      getOptions: () => ({ orientation: 'h', viewMode: 'task', expanded: new Set() }),
      measurementAt: x => (x >= 100 && x <= 400 ? { item, part } : null),
      movedMeasureRow: (row, from, to) => (to.y - from.y > 20 ? 'task:b' : row),
      onBeforeMarkChange: () => { log.undo += 1 },
      onMarkMove: m => { log.moved.push(m); Object.assign(item, m) },
      onCursorsChange: c => { log.cursors = c },
      onSegmentHover: s => { log.hover = s },
    })
    const fire = (type, x, y = RULER_H + 40, more = {}) => listeners[type]({
      button: 0, clientX: x, clientY: y, preventDefault() {}, ...more,
    })
    return { handler, fire, log, canvas }
  }

  it('drags all of it, with one step of undo', () => {
    const { handler, fire, log, canvas } = setup()
    fire('mousedown', 200)
    fire('mousemove', 203)
    assert.equal(log.hover, null, 'no tooltip in the way')
    assert.deepEqual([log.moved.length, log.undo], [0, 0], 'hardly moved')
    fire('mousemove', 230)
    assert.equal(canvas.style.cursor, 'move')
    fire('mousemove', 250, RULER_H + 80)
    fire('mouseleave', 900)
    handler._onMeasureOutside({ type: 'mouseup', button: 0, clientX: 900, clientY: 50 })
    assert.deepEqual(log.moved.at(-1), { id: 7, ns: 150, end: 450, row: 'task:b' })
    assert.deepEqual([log.undo, handler._heldMeasurement, log.cursors], [1, null, []])
    assert.equal(log.moved.length, 2)
    handler.destroy()
  })

  it('leaves a click to the timeline', () => {
    const { handler, fire, log } = setup()
    fire('mousedown', 200, 500)   // below the rows: no segment to select
    assert.deepEqual(log.cursors, [])
    fire('mouseup', 201, 500)
    assert.deepEqual([log.cursors.filter(c => c !== null).length, log.moved.length, log.undo], [1, 0, 0])
    assert.deepEqual([handler._heldMeasurement, handler._dragging, handler._draggingCursorIdx], [null, false, -1])
    handler.destroy()
  })

  it('drags an end on its own row', () => {
    const { handler, fire, log } = setup('end')
    fire('mousedown', 390)
    fire('mousemove', 440, RULER_H + 90)
    fire('mouseup', 440)
    assert.deepEqual(log.moved, [{ id: 7, ns: 100, end: 450, row: 'task:a' }])
    handler.destroy()
  })
})

describe('measurements among the marks', () => {
  it('are neither drawn nor dragged as bookmarks', () => {
    const { ctx, log } = createMockCanvas()
    drawMarksHorizontal(ctx, [M], trace, 0, 1, 1000, 500, true)
    assert.equal(log.lines.length, 0)
    assert.equal(findNearestMark([M], 100, 50), null)
    assert.equal(markKind(M), 'measurement')
    assert.equal(markKind({ type: 'something newer' }), 'bookmark')
  })

  it('survive the marks CSV, also in another timescale', () => {
    const marks = [
      { id: 1, ns: 5, label: 'b', type: 'bookmark' },
      { ...M, ns: 1000, end: 4000, row: 'task:Alpha[1]' },
    ]
    const csv = marksToCsv(marks, 'ns', 3)
    assert.equal(csv.split('\n')[0], '"type","time","ns","label","end","duration","row"')
    const strip = ({ id: _id, ...m }) => m
    assert.deepEqual(marksFromCsv(csv, 'ns'), marks.map(strip))
    assert.deepEqual(marksFromCsv(csv, 'us')[1],
      { ns: 1, end: 4, label: M.label, type: 'measurement', row: 'task:Alpha[1]' })
    // Files written before there were measurements; and one without an end.
    assert.deepEqual(marksFromCsv('"type","time","ns","label"\n"annotation","5 ns","5","x"', 'ns'),
      [{ ns: 5, label: 'x', type: 'annotation' }])
    assert.deepEqual(marksFromCsv('"type","time","ns","label"\n"measurement","5 ns","5","x"', 'ns'), [])
  })

  it('survive a session file', () => {
    const data = parsePortableSession(JSON.stringify(buildPortableSession({
      traceName: 't.btf', cursors: [], marks: [{ ...M, row: 'core:Core_0' }], markNextId: 8,
      viewport: null, timelineOptions: {},
    })))
    const tab = {}
    applyPortableSession(tab, data, {}, trace)
    assert.deepEqual(tab.marks, [{ ...M, row: 'core:Core_0' }])
    assert.ok(tab.markNextId >= 8)
    assert.equal(sanitizeMark({ ...M, end: undefined }), null)
    assert.deepEqual(sanitizeMark({ ...M, ns: 400, end: 100 }), M)
  })

  it('come back with undo', () => {
    const stack = createUndoStack()
    stack.push({ cursors: [], marks: [M], markNextId: 8 })
    assert.deepEqual(stack.undo({ cursors: [], marks: [], markNextId: 8 }).marks, [M])
  })

  it('are part of the exported SVG', () => {
    const svg = renderToSvg(trace,
      { timeStart: 0, timeEnd: 1000, scrollY: 0, canvasW: 1000, canvasH: 400 },
      { measurements: [{ ...M, label: 'a < b', row: '' }] })
    assert.match(svg, /Δ 300\.000 ns {2}a &lt; b/)
  })

  it('stay when Backspace or Delete edits their label', () => {
    const panel = readFileSync(new URL('../src/components/MarksPanel.vue', import.meta.url), 'utf8')
    const input = /<input\s+class="mark-label"[\s\S]*?\n {10}>/.exec(panel)[0]
    assert.match(input, /@keydown\.delete\.stop/)
  })

  it('can be deleted and cleared in the Marks panel', () => {
    const src = f => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8')
    assert.match(src('components/MarksPanel.vue'), /emit\('clearMeasurements'\)/)
    assert.match(src('App.vue'), /@clear-measurements="onClearMeasurements"/)
    assert.match(src('App.vue'), /@add-measurement="onAddMeasurement"/)
  })
})
