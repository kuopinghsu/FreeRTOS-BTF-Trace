import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

import { InteractionHandler } from '../src/renderer/InteractionHandler.js'
import { placeHoverBox } from '../src/utils/hoverBox.js'
import { viewportOverlapsTrace } from '../src/utils/sessionStore.js'
import { clampPan, traceTimeWindow } from '../src/utils/viewportWheel.js'

const src = readFileSync(new URL('../src/components/TimelinePanel.vue', import.meta.url), 'utf8')

/** The source of a function of TimelinePanel.vue. */
function fn(name) {
  const at = src.search(new RegExp(`^(async )?function ${name}\\(`, 'm'))
  assert.ok(at >= 0, `${name} not found`)
  return src.slice(at, src.indexOf('\n}\n', at) + 3)
}

const NAMES = ['traceTimeBounds', 'fitToTrace', 'applyViewport', 'setTimeWindow', 'zoomCenter',
  'jumpToNs', 'moveView', 'jumpToTraceStart', 'jumpToTraceEnd', 'scrollTimeAxis', 'ensureTraceViewport',
  'getCaptureSize', 'onHTrackClick', 'captureScreenshotBlob', 'zoomToTimeRange']

/** These functions on their own, with a viewport and what they call. */
function panel(trace, vp, extra = {}) {
  const viewport = { timeStart: 0, timeEnd: 1, scrollX: 0, scrollY: 0, canvasW: 800, canvasH: 600, ...vp }
  const calls = { render: 0 }
  const env = {
    props: { trace, options: {} },
    viewport,
    calls,
    orientation: { value: 'h' },
    traceBounds: { value: trace && { ...traceTimeWindow(trace), span: 0 } },
    totalColumnWidth: { value: 0 },
    showVScrollbar: { value: false },
    SCROLLBAR_SIZE: 10,
    panelEl: { value: null },
    prepareCanvasForCapture: async () => { calls.renderBefore = calls.render },
    captureCompositeScreenshotBlob: async () => 'blob',
    clampPan,
    traceTimeWindow,
    viewportOverlapsTrace,
    ...extra,
  }
  const make = new Function(...Object.keys(env), `
    const _handler = null, _interacting = false
    const emitViewportChange = () => {}, markInteracting = () => {}, showOverviewPopup = () => {}
    const scheduleRender = () => { calls.render += 1 }
    ${NAMES.map(fn).join('\n')}
    return { ${NAMES.join(', ')} }`)
  return { ...make(...Object.values(env)), viewport, calls, view: () => [viewport.timeStart, viewport.timeEnd] }
}

const TRACE = { timeMin: 0, timeMax: 100_000 }

describe('Timeline view stays inside the trace', () => {
  it('arrow keys stop at the ends and keep the zoom', () => {
    const p = panel(TRACE, { timeStart: 90_000, timeEnd: 100_000 })
    for (let i = 0; i < 8; i++) p.scrollTimeAxis(0.2)
    assert.deepEqual(p.view(), [90_000, 100_000])
    p.scrollTimeAxis(-0.5)
    assert.deepEqual(p.view(), [85_000, 95_000])
    for (let i = 0; i < 99; i++) p.scrollTimeAxis(-0.5)
    assert.deepEqual(p.view(), [0, 10_000])
  })

  it('arrow keys do nothing at Fit', () => {
    const p = panel(TRACE, { timeStart: 0, timeEnd: 100_000 })
    p.scrollTimeAxis(0.2)
    assert.deepEqual(p.view(), [0, 100_000])
  })

  it('jump to start / end shows no empty half', () => {
    const p = panel(TRACE, { timeStart: 40_000, timeEnd: 50_000 })
    p.jumpToTraceEnd()
    assert.deepEqual(p.view(), [90_000, 100_000])
    p.jumpToTraceStart()
    assert.deepEqual(p.view(), [0, 10_000])
    p.zoomCenter(2)
    assert.deepEqual(p.view(), [0, 20_000])
    p.jumpToNs(50_000)
    assert.deepEqual(p.view(), [40_000, 60_000])
  })

  it('zooms in to 1 unit at most, and still zooms out from there', () => {
    const p = panel(TRACE, { timeStart: 0, timeEnd: 100_000 })
    for (let i = 0; i < 120; i++) p.zoomCenter(0.7)
    assert.equal(p.viewport.timeEnd - p.viewport.timeStart, 1)
    p.zoomCenter(2)
    assert.equal(p.viewport.timeEnd - p.viewport.timeStart, 2)
  })
})

describe('Deep zoom', () => {
  it('survives applyViewport (tab switch, wheel over CPU Load)', () => {
    const p = panel({ timeMin: 0, timeMax: 1e12 })
    p.applyViewport({ timeStart: 499_470.875, timeEnd: 500_029.125 })
    assert.deepEqual(p.view(), [499_470.875, 500_029.125])
    p.applyViewport({ timeStart: 0, timeEnd: 1 })
    assert.deepEqual(p.view(), [0, 1])
    assert.equal(p.ensureTraceViewport(), false)
  })

  it('is what zoom to a range shows, also in a long trace', () => {
    const p = panel({ timeMin: 0, timeMax: 100e9 })
    p.zoomToTimeRange(50e9, 50e9 + 10_000, 0)
    assert.deepEqual(p.view(), [50e9, 50e9 + 10_000])
    p.zoomToTimeRange(100e9 - 10_000, 100e9, 0)
    assert.deepEqual(p.view(), [100e9 - 10_000, 100e9])
    p.zoomToTimeRange(100e9 - 0.5, 100e9, 0)
    assert.deepEqual(p.view(), [100e9 - 1, 100e9])
  })

  it('shows the whole trace for a view of another one', () => {
    const p = panel(TRACE)
    p.applyViewport({ timeStart: 200_000, timeEnd: 300_000 })
    assert.deepEqual(p.view(), [0, 100_000])
  })
})

describe('Trace whose events share one timestamp', () => {
  for (const t of [0, 5000]) {
    it(`gets a view that needs no second fit (t=${t})`, () => {
      const trace = { timeMin: t, timeMax: t }
      const p = panel(trace)
      p.fitToTrace()
      assert.deepEqual(p.view(), [t, t + 1])
      assert.equal(p.ensureTraceViewport(), false)
      p.scrollTimeAxis(0.2)
      p.zoomCenter(0.7)
      p.zoomCenter(1.5)
      assert.deepEqual(p.view(), [t, t + 1])
      const pan = InteractionHandler.prototype._clampPan.call({ _opts: { getTrace: () => trace } }, t + 3, t + 4)
      assert.deepEqual(pan, { s: t, e: t + 1 })
    })
  }
})

describe('Column scroll bar', () => {
  const extra = {
    orientation: { value: 'v' },
    totalColumnWidth: { value: 2000 }, // of the columns that pass the filter
  }

  it('a click on its end shows the last filtered column', () => {
    const p = panel(TRACE, {}, extra)
    p.onHTrackClick({ clientX: 800, currentTarget: { getBoundingClientRect: () => ({ left: 0 }) } })
    assert.equal(p.viewport.scrollX, 1200)
  })

  it('a screenshot is as wide as the filtered columns', () => {
    const p = panel(TRACE, {}, {
      ...extra,
      totalColumnWidth: { value: 450 },
      panelEl: { value: { clientWidth: 900, clientHeight: 600 } },
    })
    assert.deepEqual(p.getCaptureSize(), { captureW: 450, captureH: 600 })
  })
})

describe('Screenshot', () => {
  it('paints again afterwards, at the resolution of the screen', async () => {
    const p = panel(TRACE, {}, {
      orientation: { value: 'v' },
      panelEl: { value: { clientWidth: 900, clientHeight: 600 } },
    })
    assert.equal(await p.captureScreenshotBlob(), 'blob')
    assert.equal(p.calls.render, p.calls.renderBefore + 1)
  })
})

describe('Core View with a Core Filter', () => {
  const trace = {
    coreNames: ['Core_0', 'Core_1'],
    coreTaskOrder: new Map([['Core_0', ['T']], ['Core_1', ['T']]]),
  }
  const props = { trace, options: { viewMode: 'core' } }

  for (const name of ['findRowForTask', 'findColForTask']) {
    it(`${name} takes a collapsed core that is shown`, () => {
      const find = new Function('props', 'taskMergeKey', `${fn(name)}\nreturn ${name}`)(props, t => t)
      const shown = { type: 'core', key: 'Core_1' }
      assert.equal(find([shown], 'T'), shown)
      assert.equal(find([{ type: 'core', key: 'Core_0' }, shown], 'T').key, 'Core_0')
      assert.equal(find([], 'T'), null)
    })
  }
})

describe('Overview map', () => {
  it('is painted again when what its rows show changes', () => {
    const ctx = new Proxy({}, { get: (o, p) => o[p] ?? (() => {}), set: (o, p, v) => { o[p] = v; return true } })
    const props = { trace: {}, colorblindSafe: false, options: { viewMode: 'core', showSti: true } }
    const env = {
      props,
      ctx,
      painted: [],
      overviewCanvasEl: { value: { width: 100, height: 50, getContext: () => ctx } },
      document: { createElement: () => ({}) },
      traceBounds: { value: { lo: 0, hi: 1000 } },
      orientation: { value: 'h' },
      totalRowHeight: { value: 100 },
      totalColumnWidth: { value: 100 },
      viewport: { timeStart: 0, timeEnd: 100, scrollX: 0, scrollY: 0, canvasW: 800, canvasH: 600 },
      stiExpanded: new Set(),
      expanded: new Set(),
      RULER_H: 28,
    }
    const paint = new Function(...Object.keys(env), `
      let _ovBgCanvas = null, _ovBgTrace, _ovBgMode, _ovBgShowSti, _ovBgExpandedKey, _ovBgOrientation
      const _paintOverviewBg = () => { painted.push(1) }
      ${fn('overviewStripRect')}
      ${fn('paintOverview')}
      return paintOverview`)(...Object.values(env))
    const count = () => { paint(); return env.painted.length }
    assert.deepEqual([count(), count()], [1, 1])
    props.options.coreFilterKeys = ['Core_1']
    assert.deepEqual([count(), count()], [2, 2])
    props.colorblindSafe = true
    assert.deepEqual([count(), count()], [3, 3])
    props.options.tagRepresentations = { tag0_event: { type: 'hex' } }
    assert.deepEqual([count(), count()], [4, 4])
  })
})

describe('A press on a bookmark line', () => {
  function setup() {
    const listeners = {}
    const canvas = {
      style: {},
      addEventListener(type, f) { listeners[type] = f },
      removeEventListener() {},
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }),
    }
    const log = []
    const handler = new InteractionHandler(canvas, {
      getTrace: () => null,
      getViewport: () => ({ timeStart: 0, timeEnd: 800, canvasW: 800, canvasH: 600, scrollY: 0 }),
      getOptions: () => ({ orientation: 'h' }),
      getMarks: () => [{ id: 3, ns: 200, type: 'bookmark' }],
      onBeforeMarkChange: () => log.push('undo'),
      onMarkMove: m => log.push(m),
    })
    const fire = (type, x) => listeners[type]({ button: 0, clientX: x, clientY: 300, preventDefault() {} })
    return { handler, fire, log }
  }

  it('leaves no step in Undo when it is only a click', () => {
    const { handler, fire, log } = setup()
    fire('mousedown', 202)
    fire('mousemove', 205)
    fire('mouseup', 205)
    assert.deepEqual(log, [])
    handler.destroy()
  })

  it('moves the mark with one step of Undo', () => {
    const { handler, fire, log } = setup()
    fire('mousedown', 200)
    fire('mousemove', 230)
    fire('mousemove', 201)
    fire('mouseup', 201)
    assert.deepEqual(log, ['undo', { id: 3, ns: 230 }, { id: 3, ns: 201 }])
    handler.destroy()
  })
})

describe('Hover box', () => {
  it('goes right of its anchor, or left of it at the right edge', () => {
    assert.deepEqual(placeHoverBox(100, 200, 300, 80, 800, 600), { left: 110, top: 160 })
    assert.deepEqual(placeHoverBox(700, 200, 300, 80, 800, 600), { left: 390, top: 160 })
  })

  it('is never cut off', () => {
    assert.deepEqual(placeHoverBox(0, 0, 300, 80, 800, 600), { left: 10, top: 0 })
    assert.deepEqual(placeHoverBox(200, 600, 300, 80, 400, 600), { left: 100, top: 520 })
    assert.deepEqual(placeHoverBox(200, 20, 500, 80, 400, 60), { left: 0, top: 0 })
  })

  it('of a slice that begins before the view starts at its edge', () => {
    assert.match(src, /segmentHoverPos\.x = Math\.max\(0, seg\.start - viewport\.timeStart\) \* pxPerNs/)
    assert.match(src, /segmentHoverPos\.y = hh \+ Math\.max\(0, seg\.start - viewport\.timeStart\) \* pxPerNs/)
  })
})
