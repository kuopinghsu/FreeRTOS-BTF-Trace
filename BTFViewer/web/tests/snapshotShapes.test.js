import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  BADGE_RADIUS, buildShape, controlPoints, dashPattern, dragHandle, handleAnchor,
  hitTest, isTrivial, moveShape, nextBadgeNumber, ownHit, paintShapes, shapeSizeText,
} from '../src/utils/snapshotShapes.js'

const style = { color: '#ff4444', width: 3, dashed: false }

/** Records what a shape does to the canvas. */
function recorder() {
  const calls = []
  const state = { globalAlpha: 1, lineWidth: 1 }
  return {
    calls,
    ctx: new Proxy(state, {
      get: (t, k) => {
        if (k in t) return t[k]
        if (k === 'measureText') return s => ({ width: s.length * 10 })
        return (...args) => { calls.push([k, ...args]) }
      },
      set: (t, k, v) => { t[k] = v; return true },
    }),
  }
}

test('gaps between dashes are seen at every thickness', () => {
  for (const width of [1, 2, 3, 5, 10, 20]) {
    const [dash, gap] = dashPattern({ type: 'line', width, dashed: true })
    // Round ends reach half a thickness into the gap, and the white line
    // around a shape is wider still.
    assert.ok(gap - width >= 6, `thickness ${width}: ${gap - width} px of gap left`)
    assert.ok(dash > gap * 0.5, `thickness ${width}: dash ${dash}, gap ${gap}`)
  }
})

test('a solid shape has no dashes', () => {
  assert.deepEqual(dashPattern({ type: 'rect', width: 10 }), [])
})

test('a dashed shape is painted with its pattern', () => {
  const r = recorder()
  paintShapes(r.ctx, [{ type: 'rect', x: 0, y: 0, w: 200, h: 100, width: 10, color: '#f00', dashed: true }])
  const dashes = r.calls.filter(c => c[0] === 'setLineDash' && c[1].length).map(c => c[1])
  assert.ok(dashes.length > 0)
  for (const d of dashes) assert.deepEqual(d, [24, 24])
})

test('the number tool finds a number to move, also under another shape', () => {
  const shapes = [
    { type: 'badge', x: 100, y: 100, n: 1, r: 40 },
    { type: 'rect', x: 50, y: 50, w: 200, h: 200, width: 3 },
  ]
  assert.equal(hitTest(shapes, 100, 100, 1), 1)
  assert.equal(ownHit(shapes, 'badge', 100, 100, 1), 0)
  assert.equal(ownHit(shapes, 'badge', 139, 100, 1), 0)
  assert.equal(ownHit(shapes, 'badge', 160, 100, 1), -1)
  assert.equal(ownHit(shapes, 'rect', 100, 100, 1), -1)
})

test('a number without a size of its own has the usual one', () => {
  const shapes = [{ type: 'badge', x: 0, y: 0, n: 1 }]
  assert.equal(ownHit(shapes, 'badge', BADGE_RADIUS, 0, 1), 0)
  assert.equal(ownHit(shapes, 'badge', BADGE_RADIUS + 10, 0, 1), -1)
})

test('the text tool finds a text, and no number', () => {
  const shapes = [
    { type: 'text', x: 100, y: 100, text: 'Late', fontSize: 40 },
    { type: 'badge', x: 110, y: 110, n: 1 },
  ]
  assert.equal(ownHit(shapes, 'text', 110, 120, 1), 0)
  assert.equal(ownHit(shapes, 'text', 100, 300, 1), -1)
})

test('moving a shape keeps its size', () => {
  const line = { type: 'line', x1: 0, y1: 0, x2: 10, y2: 20 }
  moveShape(line, 5, -5)
  assert.deepEqual([line.x1, line.y1, line.x2, line.y2], [5, -5, 15, 15])
  const box = { type: 'rect', x: 1, y: 2, w: 30, h: 40 }
  moveShape(box, 5, -5)
  assert.deepEqual([box.x, box.y, box.w, box.h], [6, -3, 30, 40])
})

test('the next number follows the highest one', () => {
  assert.equal(nextBadgeNumber([]), 1)
  assert.equal(nextBadgeNumber([{ type: 'badge', n: 4 }, { type: 'badge', n: 2 }, { type: 'text' }]), 5)
})

test('a shape drawn towards the upper left is not negative', () => {
  const s = buildShape('rect', { x: 100, y: 80 }, { x: 40, y: 20 }, style)
  assert.deepEqual([s.x, s.y, s.w, s.h], [40, 20, 60, 60])
  assert.equal(isTrivial(s), false)
  assert.equal(isTrivial(buildShape('rect', { x: 5, y: 5 }, { x: 6, y: 6 }, style)), true)
})

test('only what can be dashed takes the dashes', () => {
  const dashed = { ...style, dashed: true }
  const to = { x: 90, y: 40 }
  assert.equal(buildShape('arrow', { x: 0, y: 0 }, to, dashed).dashed, true)
  assert.equal(buildShape('highlight', { x: 0, y: 0 }, to, dashed).dashed, undefined)
  assert.equal(buildShape('blur', { x: 0, y: 0 }, to, dashed).dashed, undefined)
})

test('a corner is dragged, the opposite one stays', () => {
  const s = { type: 'rect', x: 10, y: 10, w: 100, h: 50 }
  const corner = controlPoints(s).find(p => p.x === 110 && p.y === 60)
  dragHandle(s, corner.id, { x: 210, y: 160 }, handleAnchor(s, corner.id))
  assert.deepEqual([s.x, s.y, s.w, s.h], [10, 10, 200, 150])
})

test('the head of the settings tells the size', () => {
  assert.equal(shapeSizeText({ type: 'badge', n: 3 }), '#3')
  assert.equal(shapeSizeText({ type: 'line', x1: 0, y1: 0, x2: 30, y2: 40 }), '50 px')
  assert.equal(shapeSizeText({ type: 'rect', x: 0, y: 0, w: 30.4, h: 40 }), '30 × 40')
})
