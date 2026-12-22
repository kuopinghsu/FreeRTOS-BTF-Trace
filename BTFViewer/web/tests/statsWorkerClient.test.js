import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { afterEach, describe, it } from 'node:test'

import { SegStore } from '../src/parser/segStore.js'

// Vite turns `?worker&inline` imports into Worker classes. Here one runs the
// real worker script in this thread, answering in order as a Worker does.
const sent = []
const page = { fail: null }
globalThis.self = { postMessage: data => page.worker.onmessage({ data: structuredClone(data) }) }
await import('../src/parser/statsWorker.js')
globalThis.Worker = class {
  constructor() { page.worker = this }

  postMessage(message) {
    const data = structuredClone(message)
    sent.push(data.type)
    setTimeout(() => {
      if (page.fail === data.type) this.onerror?.()
      else globalThis.self.onmessage({ data })
    }, 1)
  }

  terminate() {}
}
registerHooks({
  resolve: (specifier, context, next) => (specifier.endsWith('?worker&inline')
    ? { url: 'data:text/javascript,export default globalThis.Worker', shortCircuit: true }
    : next(specifier, context)),
})
const { requestStatsCompute, terminateStatsWorker } = await import('../src/utils/statsWorkerClient.js')

/** A trace with one task that runs `runs` times for 10. */
function traceOf(task, runs) {
  const starts = Array.from({ length: runs }, (_, i) => i * 100)
  const segStore = SegStore.fromPacked({
    starts: Float64Array.from(starts).buffer,
    ends: Float64Array.from(starts, s => s + 10).buffer,
    taskIds: new Uint16Array(runs).buffer,
    coreIds: new Uint8Array(runs).buffer,
    taskStrings: [task],
    coreStrings: ['Core_0'],
  })
  return {
    segStore,
    tasks: [task],
    taskRepr: new Map([[task, task]]),
    segByMergeKey: new Map([[task, { _indices: Uint32Array.from(starts.keys()) }]]),
    timeMin: 0,
    timeMax: runs * 100,
  }
}

const all = { lo: null, hi: null, wantExec: true, wantBlock: true, wantInter: true }
const seen = data => data && [data.exec[0].name, data.exec[0].runs, data.taskCpuNs[0][1]]

describe('requestStatsCompute', () => {
  afterEach(() => {
    terminateStatsWorker()
    sent.length = 0
    page.fail = null
  })

  it('answers for the trace asked about, whichever was opened last', async () => {
    const a = traceOf('A', 3)
    const b = traceOf('B', 5)
    const got = await Promise.all([a, b, b, a].map(t => requestStatsCompute(t, all)))
    assert.deepEqual(got.map(seen), [['A', 3, 30], ['B', 5, 50], ['B', 5, 50], ['A', 3, 30]])
    // The trace is sent again only when another one took its place.
    assert.deepEqual(sent, ['register', 'compute', 'register', 'compute', 'compute', 'register', 'compute'])
  })

  it('answers for the range asked about', async () => {
    const a = traceOf('A', 5)
    const got = await requestStatsCompute(a, { ...all, lo: 95, hi: 215, wantBlock: false })
    assert.deepEqual([seen(got), got.block], [['A', 2, 20], null])
  })

  it('gives up on a failure, and sends the trace again next time', async () => {
    const a = traceOf('A', 3)
    page.fail = 'register'
    assert.equal(await requestStatsCompute(a, all), null)
    page.fail = null
    assert.deepEqual(seen(await requestStatsCompute(a, all)), ['A', 3, 30])
    assert.deepEqual(sent, ['register', 'compute', 'register', 'compute'])
  })
})

describe('StatisticsPanel', () => {
  const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')

  it('asks for its own trace and drops an answer that comes too late', () => {
    assert.match(panel, /await requestStatsCompute\(tr, [^\n]+\n[^\n]*\n\s+if \(gen !== _statsGen\) return\n/)
    assert.match(panel, /watch\(\(\) => props\.trace, \(\) => \{[^}]*_statsGen\+\+\n\s+clearStatsTables\(\)/)
  })

  it('counts the CPU time of a range for Top Tasks alone, too', () => {
    assert.match(panel, /const wantCpu = !!r && !tasksCollapsed\.value/)
    assert.match(panel, /\[statsRange, tasksCollapsed, /)
  })
})
