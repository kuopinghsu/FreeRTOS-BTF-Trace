import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import {
  HEADER_H, RULER_H, buildColumnLayout, buildRowLayout, hitTestSegment, hitTestSegmentVertical,
  render, renderVertical,
} from '../src/renderer/TimelineRenderer.js'
import { createMockCanvas } from './mockCanvas.js'

if (typeof globalThis.Path2D === 'undefined') {
  globalThis.Path2D = class { rect() {} }
}

const trace = await parseBtf(`#timeScale ns
0,Core_0,0,T,[0/1]Alpha,0,resume
1000000000,Core_0,0,T,[0/1]Alpha,0,preempt
1000000000,Core_0,0,T,[0/3]Gamma,0,resume
2000000000,Core_0,0,T,[0/3]Gamma,0,preempt
`)

describe('segments of the core rows', () => {
  const alpha = trace.tasks.find(mk => mk.includes('Alpha'))
  const view = { timeStart: 0, timeEnd: 2e9, scrollX: 0, scrollY: 0, canvasW: 1000, canvasH: 600 }
  const base = { viewMode: 'core', expanded: new Set(trace.coreNames), showSti: false }
  const filters = [{ taskFilterText: 'alpha' }, { taskFilterKeys: [alpha] }]

  /** The task found on the first row of *type*, a quarter into the time axis. */
  function hit(type, vertical, options) {
    const args = [trace, 'core', base.expanded, 0, false, new Set(), false,
      options.taskFilterKeys ?? null, options.taskFilterText ?? '']
    if (vertical) {
      const col = buildColumnLayout(...args).cols.find(c => c.type === type)
      return hitTestSegmentVertical(trace, view, options, col.x + 5, HEADER_H + 100)?.task
    }
    const row = buildRowLayout(...args).rows.find(r => r.type === type)
    return hitTestSegment(trace, view, options, 250, RULER_H + row.y + 5)?.task
  }

  it('take no clicks while a task filter hides them', () => {
    for (const vertical of [false, true]) {
      assert.match(hit('core', vertical, base), /Alpha/)
      for (const filter of filters) {
        assert.equal(hit('core', vertical, { ...base, ...filter }), undefined)
        assert.match(hit('core-task', vertical, { ...base, ...filter }), /Alpha/)
      }
    }
  })
})

describe('the selected segment', () => {
  // Alpha ends in the middle of the time axis, 5e8 pixels from its start.
  const view = { timeStart: 1e9 - 1000, timeEnd: 1e9 + 1000, scrollX: 0, scrollY: 0, canvasW: 1000, canvasH: 1000 }
  const highlightSegment = { task: '[0/1]Alpha', core: 'Core_0', start: 0, end: 1e9 }

  it('ends at its place when it is long and the view is zoomed in', () => {
    for (const vertical of [false, true]) {
      const { ctx, log } = createMockCanvas()
      Object.assign(ctx, {
        strokeRect() {}, translate() {}, rotate() {}, arc() {}, closePath() {},
      })
      const options = { showGrid: false, showSti: false, darkMode: true, highlightSegment }
      ;(vertical ? renderVertical : render)(ctx, trace, view, options)
      const bars = log.fillRects.map(r => (vertical ? [r.y - HEADER_H, r.h] : [r.x, r.w]))
      const middle = vertical ? (view.canvasH - HEADER_H) / 2 : 500
      // As the canvas adds them up, in single precision.
      const ends = bars.filter(([from]) => from === -50)
        .map(([from, size]) => Math.fround(Math.fround(from) + Math.fround(size)))
      assert.equal(ends.length, 1)
      assert.ok(Math.abs(ends[0] - middle) <= 1, `${ends[0]} for ${middle}`)    }
  })
})
