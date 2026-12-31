import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { finalizeTraceStorage } from '../src/parser/segStore.js'
import {
  initWasmAccel,
  registerTraceWasmAccel,
  getWasmHandles,
  accelVisibleRowRange,
  accelVisibleSegIndices,
  packRowLayoutWasm,
  wasmGatherStarts,
  wasmPeekF64,
} from '../src/renderer/wasmAccel.js'
import { bisectLeft, bisectRight } from '../src/utils/bisect.js'

function buildTrace() {
  const segments = []
  const tasks = []
  const taskRepr = new Map()
  const segByMergeKey = new Map()
  const timeMin = 1_000_000
  const timeMax = 5_000_000
  const span = timeMax - timeMin

  const addTask = (id, n) => {
    const raw = `[0/${id}]T${id}`
    const mk = `\x00${id}\x00T${id}`
    tasks.push(mk)
    taskRepr.set(mk, raw)
    const segs = []
    for (let i = 0; i < n; i++) {
      const start = timeMin + Math.floor(i * span / n)
      const seg = { task: raw, core: 'Core_0', start, end: start + 40 }
      segs.push(seg)
      segments.push(seg)
    }
    segByMergeKey.set(mk, segs)
  }

  // Enough small tasks that timeline uploads pass PARSE_UPLOAD_BASE (64 KiB)
  // before a ≥4096-seg gather, reproducing the old scratch overlap.
  for (let id = 1; id <= 8; id++) addTask(id, 220)
  addTask(9, 4500)
  addTask(10, 300)

  const empty = new Map()
  const coreSegs = new Map([['Core_0', segments.slice()]])
  return finalizeTraceStorage({
    timeMin,
    timeMax,
    timeScale: 'us',
    tasks,
    taskRepr,
    segments,
    coreNames: ['Core_0'],
    coreSegs,
    coreTaskOrder: new Map([['Core_0', []]]),
    coreTaskSegs: new Map([['Core_0', new Map()]]),
    segByMergeKey,
    segLodByMergeKey: new Map(segByMergeKey),
    segLodUltraByMergeKey: new Map(segByMergeKey),
    coreSegLod: new Map(coreSegs),
    coreSegLodUltra: new Map(coreSegs),
    lodTimescalePerPx: span / 4096,
    lodUltraTimescalePerPx: span / 1024,
    stiChannels: [],
  })
}

describe('accelVisibleRowRange', () => {
  it('does not use the packed rows of an older layout', async () => {
    assert.equal(await initWasmAccel(), true)
    const layout = n => Array.from({ length: n }, (_, i) => ({ y: i * 20 }))
    const band = () => 20
    const packed = packRowLayoutWasm(layout(40), band)
    assert.deepEqual(accelVisibleRowRange(layout(40), 400, 200, 0, band, packed),
      accelVisibleRowRange(layout(40), 400, 200, 0, band, null))
    // Rows were hidden; the drawing still has the old layout for one frame.
    const { i0, i1 } = accelVisibleRowRange(layout(5), 0, 2000, 0, band, packed)
    assert.ok(i0 >= 0 && i1 <= 5, `rows ${i0}..${i1} of 5`)
  })

  it('still knows the rows after a large gather or another upload', async () => {
    assert.equal(await initWasmAccel(), true)
    const rows = Array.from({ length: 23 }, (_, i) => ({ y: i * 26 }))
    const band = () => 22
    // One small trace, so that the rows lie where the scratch memory begins.
    registerTraceWasmAccel({ tasks: ['a'], segByMergeKey: new Map([['a',
      Array.from({ length: 4000 }, (_, i) => ({ start: i, end: i + 1 }))]]) })
    const packed = packRowLayoutWasm(rows, band)
    const want = accelVisibleRowRange(rows, 0, 700, 2, band, null)
    assert.deepEqual(want, { i0: 0, i1: 23 })
    const range = () => accelVisibleRowRange(rows, 0, 700, 2, band, packed)
    assert.deepEqual(range(), want)

    const starts = Float64Array.from({ length: 5000 }, (_, i) => 5_000_000 + i * 100)
    wasmGatherStarts(starts, Uint32Array.from(starts.keys()))
    assert.deepEqual(wasmPeekF64(packed.ptr, 23), rows.map(r => r.y))
    assert.deepEqual(range(), want)

    registerTraceWasmAccel(buildTrace())
    assert.deepEqual(range(), want)
  })
})

describe('registerTraceWasmAccel', () => {
  it('keeps per-task start arrays intact after a large gather upload', async () => {
    assert.equal(await initWasmAccel(), true)
    const trace = buildTrace()
    registerTraceWasmAccel(trace)

    const mk = trace.tasks[0]
    const starts = trace.segStartByMergeKey.get(mk)
    const handles = getWasmHandles(trace, 'task', mk)
    assert.ok(handles?.raw?.starts?.len === starts.length)
    assert.deepEqual(wasmPeekF64(handles.raw.starts.ptr, 4), [...starts.slice(0, 4)])
    assert.deepEqual(
      wasmPeekF64(handles.raw.starts.ptr + (starts.length - 2) * 8, 2),
      [starts[starts.length - 2], starts[starts.length - 1]],
    )

    const lo = 1_800_000
    const hi = 3_200_000
    const ld = {
      segs: trace.segByMergeKey.get(mk),
      starts,
      lodSegs: trace.segLodByMergeKey.get(mk),
      lodStarts: trace.segLodStartsByMergeKey.get(mk),
      ultraSegs: trace.segLodUltraByMergeKey.get(mk),
      ultraStarts: trace.segLodUltraStartsByMergeKey.get(mk),
    }
    const q = accelVisibleSegIndices(handles, ld, lo, hi, 0, Infinity, Infinity)
    const jsFrom = Math.max(0, bisectLeft(starts, lo) - 1)
    const jsTo = bisectRight(starts, hi) - 1
    assert.equal(q.from, jsFrom)
    assert.equal(q.to, jsTo)
    assert.ok(q.to - q.from + 1 > 10)
  })
})
