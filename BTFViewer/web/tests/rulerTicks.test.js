import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  formatTime,
  firstTickOnOrBefore,
  firstTickOnOrAfter,
  gridTicks,
  niceStep,
  render,
  renderVertical,
  tickOrigin,
} from '../src/renderer/TimelineRenderer.js'
import { renderToSvg } from '../src/renderer/SvgExporter.js'
import { parseBtf } from '../src/parser/btfParser.js'
import { createMockCanvas } from './mockCanvas.js'

if (typeof globalThis.Path2D === 'undefined') {
  globalThis.Path2D = class { rect() {} }
}

describe('ticks at large times', () => {
  it('counts on where a step is below the spacing of doubles', () => {
    assert.deepEqual([...gridTicks(0, 5, 12)], [0, 5, 10])
    const t = 1_790_000_000_000_000   // the next double is 0.25 higher
    assert.deepEqual([...gridTicks(t, 0.1, t + 0.5)], [t, t + 0.25, t + 0.5])
  })

  it('draws a view of one unit of an epoch trace', async () => {
    const t = 1_790_000_000_000_000
    const trace = await parseBtf(
      `#timeScale us\n${t},Core_0,0,T,[0/1]A,0,resume\n${t + 1000},Core_0,0,T,[0/1]A,0,preempt\n`)
    const vp = { timeStart: t + 499, timeEnd: t + 500, scrollX: 0, scrollY: 0, canvasW: 1000, canvasH: 300 }
    for (const draw of [render, renderVertical]) {
      const { ctx, log } = createMockCanvas()
      Object.assign(ctx, { translate() {}, rotate() {}, strokeRect() {} })
      draw(ctx, trace, vp, { showGrid: true })
      assert.ok(log.fillTexts.length >= 2)
    }
    assert.match(renderToSvg(trace, vp, { showGrid: true }), /<svg/)
  })
})

describe('ruler ticks anchored at timeMin', () => {
  it('example-8cores start is 1.014 s, not 1.000 s', () => {
    // BTF timeScale=us; first event at 1014005 µs.
    assert.equal(formatTime(1014005, 'us'), '1.014 s')
  })

  it('fit-to-window first tick is timeMin (desktop parity)', () => {
    const timeMin = 1014005
    const timeMax = 1014005 + 5_000_000
    const step = niceStep(timeMax - timeMin)
    const origin = tickOrigin({ timeMin })
    const first = firstTickOnOrBefore(timeMin, step, origin)
    assert.equal(first, timeMin)
    assert.equal(formatTime(first, 'us'), '1.014 s')
  })

  it('does not place an absolute 1.000 s tick before a 1.014 s start', () => {
    const timeMin = 1014005
    const step = 200000 // 0.2 s in µs
    const origin = tickOrigin({ timeMin })
    const absSnap = Math.ceil(timeMin / step) * step // old web behavior
    assert.ok(absSnap >= 1_000_000)
    // Origin-anchored first tick stays at timeMin when fitting.
    assert.equal(firstTickOnOrBefore(timeMin, step, origin), timeMin)
    assert.equal(firstTickOnOrAfter(timeMin, step, origin), timeMin)
  })
})
