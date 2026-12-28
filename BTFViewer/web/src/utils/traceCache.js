/** IndexedDB cache of the open traces, for the tabs of a restored session. */

const DB_NAME = 'btf-viewer-traces-v1'
/** Parsed traces, by trace key (`name`, as earlier versions called it). */
const STORE = 'traces'
/** The text of the files (gzip): saving a workspace or a slice needs it. */
const SOURCES = 'sources'

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 2)
    req.onupgradeneeded = () => {
      for (const store of [STORE, SOURCES]) {
        if (!req.result.objectStoreNames.contains(store)) {
          req.result.createObjectStore(store, { keyPath: 'name' })
        }
      }
    }
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

/** Run *work* on the store; resolves with the result of the request it returns. */
async function withStore(store, mode, work) {
  const db = await openDb()
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(store, mode)
      const req = work(tx.objectStore(store))
      tx.oncomplete = () => resolve(req?.result)
      tx.onerror = () => reject(tx.error)
      tx.onabort = () => reject(tx.error)
    })
  } finally {
    db.close()
  }
}

function packText(text) {
  const blob = new Blob([text])
  if (typeof CompressionStream === 'undefined') return { blob, gzip: false }
  return new Response(blob.stream().pipeThrough(new CompressionStream('gzip'))).blob()
    .then(packed => ({ blob: packed, gzip: true }))
}

/** Store a parsed trace (from parser/worker) and the text of its file. */
export async function putTrace(key, packed, sourceText = null) {
  if (!key || !packed) return
  // The text first: Chrome refuses a parsed trace above 127 MB, and the text
  // is then read again.
  try {
    if (sourceText) {
      const source = await packText(sourceText)
      await withStore(SOURCES, 'readwrite', s => s.put({ name: key, ...source }))
    }
  } catch {
    /* quota / private mode */
  }
  try {
    await withStore(STORE, 'readwrite', s => s.put({ name: key, packed, updatedAt: Date.now() }))
  } catch {
    /* too large / quota / private mode */
  }
}

export async function getTrace(key) {
  if (!key) return null
  try {
    return (await withStore(STORE, 'readonly', s => s.get(key)))?.packed ?? null
  } catch {
    return null
  }
}

/** The text of the trace's file, or null when it is not stored. */
export async function getTraceSource(key) {
  if (!key) return null
  try {
    const row = await withStore(SOURCES, 'readonly', s => s.get(key))
    if (!row?.blob) return null
    const stream = row.gzip ? row.blob.stream().pipeThrough(new DecompressionStream('gzip')) : row.blob
    return await new Response(stream).text()
  } catch {
    return null
  }
}

/** Drop the cached traces that are not among *keepKeys*. */
export async function pruneTraces(keepKeys) {
  const keep = new Set(keepKeys || [])
  try {
    for (const store of [STORE, SOURCES]) {
      const drop = (await withStore(store, 'readonly', s => s.getAllKeys())).filter(k => !keep.has(k))
      if (drop.length) {
        await withStore(store, 'readwrite', (s) => { for (const k of drop) s.delete(k) })
      }
    }
  } catch {
    /* ignore */
  }
}
