/**
 * The open traces of this browser tab. Browser tabs share the saved session
 * and the trace cache, so each one keeps its own list for a reload, and tells
 * the others which cached traces it still needs.
 */
const OWN_KEY = 'btf-viewer-window'
const SHARED_PREFIX = 'btf-viewer-window:'
/** Without a sign of life (a crash, or a computer asleep). */
const LOST_AFTER_MS = 7 * 24 * 3600 * 1000
/** A reload ends a page too, and is back in a moment. */
const CLOSED_AFTER_MS = 10 * 60 * 1000

let _own = null

function writeShared(closed = false) {
  try {
    localStorage.setItem(SHARED_PREFIX + _own.id, JSON.stringify({
      at: Date.now(), closed, keys: _own.openTabs.map(t => t.key),
    }))
  } catch {
    /* quota / private mode */
  }
}

/**
 * What this browser tab had open before a reload: `{ openTabs, activeTabKey }`,
 * or null for a new one. The entry exists only while no page is alive, so a
 * duplicated browser tab does not take over the identity of the first.
 */
export function takeWindowSession() {
  let before = null
  try {
    before = JSON.parse(sessionStorage.getItem(OWN_KEY))
    sessionStorage.removeItem(OWN_KEY)
  } catch {
    /* no storage */
  }
  const known = !!before?.id && Array.isArray(before.openTabs)
  _own = known ? before : { id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`, openTabs: [] }
  if (typeof window !== 'undefined') {
    window.addEventListener('pagehide', () => {
      try { sessionStorage.setItem(OWN_KEY, JSON.stringify(_own)) } catch { /* no storage */ }
      writeShared(true)
    })
    window.addEventListener('pageshow', (e) => {
      if (!e.persisted) return
      try { sessionStorage.removeItem(OWN_KEY) } catch { /* no storage */ }
      writeShared()
    })
  }
  if (known) writeShared()
  return known ? before : null
}

export function saveWindowSession({ openTabs, activeTabKey }) {
  if (!_own) return
  _own = { id: _own.id, openTabs, activeTabKey }
  writeShared()
}

/** The keys of the traces that some browser tab has open. */
export function tracesInUse(now = Date.now()) {
  const inUse = new Set((_own?.openTabs || []).map(t => t.key))
  try {
    const entries = Object.keys(localStorage).filter(k => k.startsWith(SHARED_PREFIX))
    for (const entry of entries) {
      let win = null
      try { win = JSON.parse(localStorage.getItem(entry)) } catch { /* damaged */ }
      const age = now - (win?.at || 0)
      if (!Array.isArray(win?.keys) || age > (win.closed ? CLOSED_AFTER_MS : LOST_AFTER_MS)) {
        localStorage.removeItem(entry)
      } else {
        for (const key of win.keys) inUse.add(key)
      }
    }
  } catch {
    /* no storage */
  }
  return inUse
}
