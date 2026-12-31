import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'
import { gunzipSync } from 'node:zlib'

import { parseBtf } from '../src/parser/btfParser.js'
import {
  RULER_H, RULER_W,
  buildColumnLayout, buildRowLayout, hitTestSti, hitTestStiVertical, render, renderVertical,
} from '../src/renderer/TimelineRenderer.js'
import { renderToSvg } from '../src/renderer/SvgExporter.js'
import { renderVerticalToSvg } from '../src/renderer/verticalSvg.js'
import { getTimelineLayout, setTimelineLayout } from '../src/utils/timelineLayout.js'
import { createMockCanvas } from './mockCanvas.js'

if (typeof globalThis.Path2D === 'undefined') {
  globalThis.Path2D = class { rect() {} }
}

/** Records rectangles (with the clip they are drawn in) and line points. */
function recorder() {
  const rects = []
  const points = []
  const stack = []
  let clip = null
  let rect = null
  const own = {
    rects,
    points,
    measureText: text => ({ width: text.length * 6 }),
    save: () => stack.push(clip),
    restore: () => { clip = stack.pop() },
    rect: (...r) => { rect = r },
    clip: () => { clip = rect },
    fillRect(x, y, w, h) { rects.push({ x, y, w, h, color: own.fillStyle, clip }) },
    moveTo: (x, y) => points.push([x, y]),
    lineTo: (x, y) => points.push([x, y]),
  }
  return new Proxy(own, { get: (o, p) => (p in o ? o[p] : () => {}) })
}

const TWO_CHANNELS = `#timeScale ns
0,Core_0,0,T,[0/1]A,0,resume
500,Core_0,0,STI,chanA,0,trigger,noteA
500,Core_0,0,STI,chanB,0,trigger,noteB
1000,Core_0,0,T,[0/1]A,0,preempt
`
const TAG = `#timeScale ns
0,Core_0,0,T,[0/1]A,0,resume
100,Core_0,0,STI,tag0_event,0,trigger,10
600,Core_0,0,STI,tag0_event,0,trigger,90
1000,Core_0,0,T,[0/1]A,0,preempt
`
const VIEW = { timeStart: 0, timeEnd: 1000, scrollX: 0, scrollY: 0, canvasW: 1000, canvasH: 1000 }

const stiLineStyle = getTimelineLayout().stiLineStyle
afterEach(() => setTimelineLayout({ stiLineStyle }))

describe('vertical timeline', () => {
  it('shows the sequence of tasks in the column of a core, as the row does', async () => {
    const file = new URL('../../../tracedata/example-4cores.btf.gz', import.meta.url)
    const trace = await parseBtf(gunzipSync(readFileSync(file)).toString())
    const opts = { viewMode: 'core', expanded: new Set(), showSti: false, showGrid: false }
    const vp = { ...VIEW, timeStart: trace.timeMin, timeEnd: trace.timeMax }
    const vert = recorder()
    renderVertical(vert, trace, vp, { ...opts, labelHeaderH: 0, skipColumnHeaders: true })
    const horiz = recorder()
    render(horiz, trace, { ...vp, canvasH: 1000 + RULER_H }, opts)
    const { cols } = buildColumnLayout(trace, 'core', new Set(), 0, false)
    const { rows } = buildRowLayout(trace, 'core', new Set(), 0, false)
    cols.forEach((col, i) => {
      const down = vert.rects.filter(r => r.x === col.x + 1 && r.w === 24)
      const across = horiz.rects.filter(r => r.y === rows[i].y + RULER_H + 1)
      assert.deepEqual(down.map(r => [r.y, r.h, r.color]), across.map(r => [r.x, r.w, r.color]))
      assert.ok(new Set(down.map(r => r.color)).size > 5)
    })
  })

  it('draws tag waveforms with steps when the line style says so', async () => {
    const trace = await parseBtf(TAG)
    const opts = { stiExpanded: new Set(['tag0_event']), showGrid: false }
    const path = () => {
      const ctx = recorder()
      renderVertical(ctx, trace, VIEW, { ...opts, labelHeaderH: 0, skipColumnHeaders: true })
      const from = ctx.points.findIndex(p => p[1] === 100 && p[0] > RULER_W)
      return ctx.points.slice(from, from + 3)
    }
    const polyline = () => renderToSvg(trace, VIEW, opts).match(/<polyline points="([^"]*)"/)[1]
      .split(' ').map(p => p.split(',').map(Number))

    setTimelineLayout({ stiLineStyle: 'linear' })
    assert.equal(path()[1][1], 600)
    assert.notEqual(path()[1][0], path()[0][0])
    assert.equal(polyline().length, 2)

    setTimelineLayout({ stiLineStyle: 'step' })
    const [low, corner, high] = path()
    assert.deepEqual(corner, [low[0], 600])
    assert.equal(high[1], 600)
    assert.ok(high[0] > low[0])
    const [a, b, c] = polyline()
    assert.deepEqual(b, [c[0], a[1]])
  })

  it('goes on with the line of a tag to the samples outside the view in the SVG', async () => {
    const trace = await parseBtf(TAG)
    const opts = { stiExpanded: new Set(['tag0_event']), showGrid: false }
    const svg = (timeStart, timeEnd) => renderToSvg(trace, { ...VIEW, timeStart, timeEnd }, opts)
    const line = text => text.match(/<polyline points="([^"]*)"/)[1].split(' ').map(p => p.split(',').map(Number))
    setTimelineLayout({ stiLineStyle: 'linear' })
    // 1000 px for 200 ns: 100 and 600 are 1000 px to the left and 500 px behind the end.
    const between = line(svg(300, 500))
    assert.equal(between.length, 2)
    assert.equal(between[1][0] - between[0][0], 2500)
    assert.doesNotMatch(svg(300, 500), /r="2.5"/)
    assert.equal(line(svg(0, 500)).length, 2)
    setTimelineLayout({ stiLineStyle: 'step' })
    const [a, b, c] = line(svg(0, 500))
    assert.deepEqual(b, [c[0], a[1]])
  })
})

describe('STI marker under the pointer', () => {
  it('shows its time with the decimals of the settings', () => {
    const read = name => readFileSync(new URL(`../src/components/${name}.vue`, import.meta.url), 'utf8')
    assert.match(read('StiTooltip'), /formatTime\(stiEvent\.time, timeScale, timeDecimals\)/)
    assert.match(read('TimelinePanel').match(/<StiTooltip[^>]*>/)[0], /:time-decimals="timeDecimals"/)
  })

  it('belongs to the row or column the pointer is in', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const want = { chanA: 'noteA', chanB: 'noteB' }
    for (const row of buildRowLayout(trace, 'task', new Set(), 0, true).rows) {
      for (const dy of [1, 8, 14]) {
        const hit = hitTestSti(trace, VIEW, {}, 500, RULER_H + row.y + dy)
        assert.equal(hit?.note, want[row.key], `${row.label} +${dy}`)
      }
    }
    for (const col of buildColumnLayout(trace, 'task', new Set(), 0, true).cols) {
      for (const dx of [1, 13, 25]) {
        const hit = hitTestStiVertical(trace, VIEW, { vertHeaderH: 0 }, col.x + dx, 500)
        assert.equal(hit?.note, want[col.key], `${col.label} +${dx}`)
      }
    }
  })
})

describe('selected segment', () => {
  it('stays below the ruler and right of the time column', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const highlightSegment = trace.segments[0]
    const horiz = recorder()
    render(horiz, trace, { ...VIEW, scrollY: 12 }, { highlightSegment })
    assert.deepEqual(horiz.rects.at(-1).clip, [0, RULER_H, 1000, 1000 - RULER_H])
    const vert = recorder()
    renderVertical(vert, trace, { ...VIEW, scrollX: 12 }, { highlightSegment, labelHeaderH: 0, skipColumnHeaders: true })
    const enlarged = vert.rects.find(r => r.w > 26 && r.w < 40)
    assert.equal(enlarged.clip[0], RULER_W)
  })

  it('is 10 % larger than its row or column, whatever the row size', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const highlightSegment = trace.segments[0]
    const { rowH, rowGap } = getTimelineLayout()
    try {
      setTimelineLayout({ rowH: 60, rowGap: 20 })
      const horiz = recorder()
      render(horiz, trace, VIEW, { highlightSegment })
      assert.ok(horiz.rects.some(r => Math.abs(r.h - 88) < 1e-6))
      const vert = recorder()
      renderVertical(vert, trace, VIEW, { highlightSegment, labelHeaderH: 0, skipColumnHeaders: true })
      const { cols } = buildColumnLayout(trace, 'task', new Set())
      const enlarged = vert.rects.filter(r => r.w > 26 && r.w < 60 && r.color === cols[0].color)
      assert.equal(enlarged.length, 1)
      assert.ok(Math.abs(enlarged[0].w - 28.6) < 1e-6)
    } finally {
      setTimelineLayout({ rowH, rowGap })
    }
  })

  it('has its name at the visible part when it starts before the view', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const highlightSegment = trace.segments[0]
    const view = { ...VIEW, timeStart: 500, timeEnd: 900 }
    const names = () => {
      const ctx = createMockCanvas().ctx
      const at = []
      Object.assign(ctx, {
        strokeRect() {}, rotate() {}, arc() {}, translate(x, y) { ctx.moved = [x, y] },
        fillText(text, x, y) { at.push({ text, x: ctx.moved && !x ? ctx.moved[1] : x, y }) },
      })
      return { ctx, starts: () => at.filter(t => t.text.includes('A')).map(t => t.x) }
    }
    const horiz = names()
    render(horiz.ctx, trace, view, { highlightSegment })
    assert.deepEqual([...new Set(horiz.starts())], [3])
    const vert = names()
    renderVertical(vert.ctx, trace, view, { highlightSegment, labelHeaderH: 0, skipColumnHeaders: true })
    assert.deepEqual([...new Set(vert.starts())], [3])
  })
})

describe('SVG of the timeline', () => {
  it('has the name of a long bar at its visible part', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const svg = renderToSvg(trace, { ...VIEW, timeStart: 500, timeEnd: 900 })
    const { labelW } = getTimelineLayout()
    const x = labelW + 3
    assert.match(svg, new RegExp(`<text x="${x}" [^>]*clip-path="url\\(#seg-label-0\\)">[^<]*A`))
    assert.match(svg, new RegExp(`<clipPath id="seg-label-0"><rect x="${x}" [^>]*width="994"`))
    // Only 20 px of it are in view: no name, as on the canvas.
    const short = await parseBtf(TWO_CHANNELS.replace('1000,', '508,'))
    assert.doesNotMatch(renderToSvg(short, { ...VIEW, timeStart: 500, timeEnd: 900 }), /seg-label/)
  })

  it('has the times with the decimals of the settings', async () => {
    const trace = await parseBtf(TWO_CHANNELS.replace('#timeScale ns', '#timeScale us'))
    const options = {
      cursors: [100, 400], marks: [[700, '', '#FFD700', 'bookmark']], showSti: false, timeDecimals: 5,
    }
    const svg = renderToSvg(trace, VIEW, options)
    for (const t of ['C1: 100.00000 µs', 'C2: 400.00000 µs', 'Δ 300.00000 µs', '700.00000 µs']) {
      assert.ok(svg.includes(`>${t}<`), t)
    }
    const down = renderVerticalToSvg(trace, VIEW, {
      ...options, marks: [{ id: 1, ns: 700, label: '', type: 'bookmark' }],
    })
    assert.ok(down.includes('>700.00000 µs<'))
  })

  it('leaves out characters that XML does not allow', async () => {
    const trace = await parseBtf(TWO_CHANNELS.replaceAll(']A', ']A\x01b'))
    for (const svg of [renderToSvg(trace, VIEW), renderVerticalToSvg(trace, VIEW)]) {
      assert.match(svg, /Ab/)
      // eslint-disable-next-line no-control-regex
      assert.doesNotMatch(svg, /[\x00-\x08\x0b\x0c\x0e-\x1f]/)
    }
  })

  it('has the time running down in the vertical layout', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const svg = renderVerticalToSvg(trace, { ...VIEW, canvasH: 800 }, {
      headerH: 200,
      cursors: [250],
      marks: [{ id: 1, ns: 500, label: 'a < b', type: 'bookmark' }],
      measurements: [{ id: 2, ns: 100, end: 400, label: 'm', row: '', type: 'measurement' }],
      tagRepresentations: { chanA: { alias: 'Speed' } },
    })
    assert.match(svg, /^<svg [^>]*width="1000" height="1000"/)
    const { cols } = buildColumnLayout(trace, 'task', new Set(), 0, true)
    // The task runs all the time: its bar fills the column below the names.
    assert.match(svg, new RegExp(`<rect x="${cols[0].x + 1}" y="200" width="24" height="800"`))
    assert.match(svg, />C1: 250[^<]*<\/text>/)
    assert.match(svg, />a &lt; b<\/text>/)
    assert.match(svg, />Δ 300[^<]* m<\/text>/)
    assert.match(svg, />Speed<\/text>/)
    assert.doesNotMatch(svg, />chanA<\/text>/)
    assert.match(svg, />chanB<\/text>/)
    assert.doesNotMatch(svg, /NaN|undefined/)
    assert.equal(svg.match(/<g /g).length, svg.match(/<\/g>/g).length)
    const src = readFileSync(new URL('../src/components/TimelinePanel.vue', import.meta.url), 'utf8')
    assert.match(src, /if \(orientation\.value === 'v'\) return captureVerticalSvg\(\)/)
  })

  it('shows the columns that were scrolled into view', async () => {
    const trace = await parseBtf(TWO_CHANNELS)
    const { cols } = buildColumnLayout(trace, 'task', new Set(), 0, true)
    const svg = renderVerticalToSvg(trace, { ...VIEW, scrollX: cols[1].x - RULER_W })
    const names = [...svg.matchAll(/rotate\(-90\)">([^<]*)</g)].map(m => m[1])
    assert.deepEqual(names, ['chanA', 'chanB'])
  })
})
