/**
 * Client for the statistics Web Worker (table compute off the main thread).
 */
import { segIndicesMapFromTrace } from '../parser/statsCompute.js'

let _worker = null
let _initPromise = null
let _seq = 0
/** The one trace the worker holds; weak, so that a closed tab can be freed. */
let _held = new WeakSet()
const _callbacks = new Map()

function wireWorker(worker) {
  worker.onmessage = ({ data }) => {
    const cb = _callbacks.get(data.id)
    _callbacks.delete(data.id)
    cb?.(data)
  }
  worker.onerror = () => {
    _held = new WeakSet()
    for (const cb of _callbacks.values()) cb({ type: 'error' })
    _callbacks.clear()
  }
}

async function ensureWorker() {
  if (_worker) return _worker
  if (_initPromise) return _initPromise

  _initPromise = (async () => {
    try {
      if (!globalThis.Worker) return null
      const InlineWorker = (await import('../parser/statsWorker.js?worker&inline')).default
      const worker = new InlineWorker()
      wireWorker(worker)
      _worker = worker
      return worker
    } catch {
      return null
    }
  })()

  return _initPromise
}

function copyArrayBuffer(buf) {
  return buf.slice(0)
}

function registerTrace(worker, trace) {
  const store = trace.segStore
  _held = new WeakSet()
  worker.postMessage({
    type: 'register',
    store: {
      starts: copyArrayBuffer(store.starts.buffer),
      ends: copyArrayBuffer(store.ends.buffer),
      taskIds: copyArrayBuffer(store.taskIds.buffer),
      coreIds: copyArrayBuffer(store.coreIds.buffer),
      taskStrings: store.taskStrings,
      coreStrings: store.coreStrings,
    },
    tasks: trace.tasks,
    taskRepr: [...trace.taskRepr.entries()],
    segIndicesByMk: [...segIndicesMapFromTrace(trace).entries()].map(([mk, idx]) => [
      mk, idx.buffer,
    ]),
    timeMin: trace.timeMin,
    timeMax: trace.timeMax,
    openAtEndTasks: [...(trace.openAtEndTasks || [])],
  })
  _held.add(trace)
}

/** The tables of `trace`, or null when the worker cannot make them.
 *  The worker handles its messages in order, so a trace sent just before is
 *  the one it computes on. */
export async function requestStatsCompute(trace, {
  lo,
  hi,
  wantExec,
  wantBlock,
  wantInter,
}) {
  const worker = await ensureWorker()
  if (!worker || !trace?.segStore) return null

  const id = ++_seq
  return new Promise((resolve) => {
    _callbacks.set(id, data => resolve(data.type === 'error' ? null : data))
    try {
      if (!_held.has(trace)) registerTrace(worker, trace)
      worker.postMessage({
        type: 'compute',
        id,
        lo,
        hi,
        wantExec: !!wantExec,
        wantBlock: !!wantBlock,
        wantInter: !!wantInter,
      })
    } catch {
      _callbacks.delete(id)
      resolve(null)
    }
  })
}

export function terminateStatsWorker() {
  if (_worker) {
    _worker.terminate()
    _worker = null
    _held = new WeakSet()
    _initPromise = null
    _callbacks.clear()
  }
}
