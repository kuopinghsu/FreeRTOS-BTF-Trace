/** Persist web viewer layout, tabs, and per-trace state in localStorage. */

import { tagPreferences } from './tagAnalysis.js'
import { dumpInvestigation, loadInvestigation } from './investigationNotebook.js'
import { sanitizeMark } from './marks.js'
import { mergeChanged } from './storedMerge.js'
import { traceTimeWindow } from './viewportWheel.js'

export function sanitizeTagRepresentations(value) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
  return Object.fromEntries(Object.entries(value).filter(([channel, format]) =>
    /^tag(?:[0-7])?_event$/i.test(channel) && (['uint32', 'int32', 'float32', 'log2-uint32'].includes(format) || (format && typeof format === 'object' && ['uint32', 'int32', 'float32'].includes(format.format)))).map(([ch, value]) => [ch, tagPreferences(value)]))
}

const SESSION_KEY = 'btf-viewer-session-v2'
/** Traces that keep their saved marks and view; the least recently used go. */
const MAX_TAB_STATES = 64

export function loadSession() {
  try {
    const raw = localStorage.getItem(SESSION_KEY)
      || localStorage.getItem('btf-viewer-session-v1')
    const session = raw ? JSON.parse(raw) : null
    if (session) {
      session.tabStateByTraceName = mergeLegacyTabFilters(
        session.tabStateByTraceName, session.tabFiltersByTraceName)
      delete session.tabFiltersByTraceName
    }
    return session
  } catch {
    return null
  }
}

function writeSession(session) {
  try {
    localStorage.setItem(SESSION_KEY, JSON.stringify(session))
  } catch {
    /* quota / private mode */
  }
}

/**
 * Save what this window changed since *last*, the session it loaded or saved
 * before: other windows save into the same one. Returns the saved session.
 */
export function saveSession(session, last = null) {
  const stored = loadSession() || {}
  const out = { ...stored, ...session }
  delete out.openTabNames           // of earlier versions, now openTabs
  delete out.activeTabName
  for (const part of ['timelineOptions', 'layout']) {
    if (session[part]) out[part] = mergeChanged(stored[part], last?.[part], session[part])
  }
  for (const part of ['aiCase', 'findingsTriage']) {
    if (last && JSON.stringify(last[part] ?? null) === JSON.stringify(session[part] ?? null)) {
      out[part] = stored[part] ?? null
    }
  }
  const states = { ...stored.tabStateByTraceName }
  for (const [key, state] of Object.entries(session.tabStateByTraceName || {})) {
    const merged = mergeChanged(states[key], last?.tabStateByTraceName?.[key], state)
    delete states[key]
    states[key] = merged            // the last one is the most recently used
  }
  const keys = Object.keys(states)
  for (const key of keys.slice(0, Math.max(0, keys.length - MAX_TAB_STATES))) delete states[key]
  out.tabStateByTraceName = states
  writeSession(out)
  return out
}

/**
 * The saved state of a trace, or null. A state that an earlier version saved
 * by the file name alone goes to the first trace of that name.
 */
export function takeTabState(key, name) {
  const session = loadSession()
  const states = session?.tabStateByTraceName
  if (!states) return null
  if (!states[key] && states[name] && key !== name) {
    states[key] = states[name]
    delete states[name]
    writeSession(session)
  }
  return states[key] ?? null
}

/** The open traces of a saved session: `[{ key, name }]`. */
export function sessionTabs(session) {
  const tabs = session?.openTabs ?? session?.openTabNames?.map?.(name => ({ key: name, name }))
  return Array.isArray(tabs) ? tabs.filter(t => t?.key && t.name) : []
}

/**
 * The saved session for an Eclipse trace editor. All editors share the session,
 * but each shows its own trace only, so the open tabs, the AI case and the
 * triage of another editor are left out. Marks and views stay: they go by trace.
 */
export function sessionForTraceEditor(session) {
  if (!session) return session
  const out = { ...session, openTabs: [], activeTabKey: null, aiCase: null, findingsTriage: null }
  delete out.openTabNames
  delete out.activeTabName
  return out
}

/** Per-tab legend filter fields. Heatmap spotlight is never persisted. */
export function snapshotTabFilters(tab) {
  if (!tab) return null
  return {
    taskFilterText: tab.taskFilterText || '',
    migratedOnlyFilter: !!tab.migratedOnlyFilter,
    taskFilterKeys: null,
    heatmapFilterLabel: null,
    coreFilterKeys: Array.isArray(tab.coreFilterKeys) ? tab.coreFilterKeys : null,
  }
}

export function applyTabFilters(tab, filters) {
  if (!tab || !filters) return
  tab.taskFilterText = filters.taskFilterText ?? ''
  tab.migratedOnlyFilter = !!filters.migratedOnlyFilter
  tab.taskFilterKeys = filters.taskFilterKeys ?? null
  tab.heatmapFilterLabel = filters.heatmapFilterLabel ?? null
  tab.coreFilterKeys = Array.isArray(filters.coreFilterKeys) ? filters.coreFilterKeys : null
}

export function sanitizeTabFilters(src) {
  if (!src || typeof src !== 'object') return null
  return {
    taskFilterText: typeof src.taskFilterText === 'string' ? src.taskFilterText : '',
    migratedOnlyFilter: !!src.migratedOnlyFilter,
    // Heatmap drill-down is ephemeral — opening a trace always shows all tasks.
    taskFilterKeys: null,
    heatmapFilterLabel: null,
    coreFilterKeys: Array.isArray(src.coreFilterKeys) ? src.coreFilterKeys.filter(c => typeof c === 'string') : null,
  }
}

function sanitizeCursors(cursors) {
  if (!Array.isArray(cursors)) return null
  return cursors.map(c => {
    if (c == null) return null
    const n = Number.parseInt(c, 10)
    return Number.isFinite(n) ? n : null
  })
}

function sanitizeMarks(marks) {
  return Array.isArray(marks) ? marks.map(sanitizeMark).filter(Boolean) : []
}

function sanitizeViewport(vp) {
  if (!vp || typeof vp !== 'object') return null
  const t0 = Number(vp.timeStart)
  const t1 = Number(vp.timeEnd)
  if (!Number.isFinite(t0) || !Number.isFinite(t1)) return null
  return {
    timeStart: t0,
    timeEnd: t1,
    scrollY: Number.isFinite(Number(vp.scrollY)) ? Number(vp.scrollY) : 0,
    scrollX: Number.isFinite(Number(vp.scrollX)) ? Number(vp.scrollX) : 0,
    canvasW: Math.max(1, Number(vp.canvasW) || 1),
    canvasH: Math.max(1, Number(vp.canvasH) || 1),
  }
}

export function sanitizeOpenPlot(plot) {
  if (!plot || typeof plot !== 'object') return null
  const out = { ...plot }
  if (out.mk != null) out.mk = String(out.mk)
  if (out.kind != null) out.kind = String(out.kind)
  return out
}

export function sanitizeSectionCollapsed(src) {
  if (!src || typeof src !== 'object') return null
  const out = {}
  for (const [k, v] of Object.entries(src)) {
    if (typeof v === 'boolean') out[k] = v
  }
  return Object.keys(out).length ? out : null
}

/** Full per-trace tab state (viewport, cursors, marks, filters, find, stats). */
export function snapshotTabState(tab) {
  if (!tab?.trace) return null
  const filters = snapshotTabFilters(tab)
  return {
    tagRepresentations: sanitizeTagRepresentations(tab.tagRepresentations),
    timelineViewport: sanitizeViewport(tab.timelineViewport),
    cursors: sanitizeCursors(tab.cursors),
    marks: sanitizeMarks(tab.marks),
    markNextId: tab.markNextId ?? 1,
    findQuery: tab.findQuery ?? '',
    findMode: tab.findMode ?? 'contains',
    pinnedHighlightKey: tab.pinnedHighlightKey ?? null,
    highlightSegment: tab.highlightSegment
      ? { ...tab.highlightSegment }
      : null,
    cpuLoadExpanded: tab.cpuLoadExpanded !== false,
    scopeToCursors: tab.scopeToCursors !== false,
    openPlot: sanitizeOpenPlot(tab.openPlot),
    investigation: sanitizeInvestigation(tab.investigation),
    ...filters,
  }
}

/** Keep only a non-empty investigation notebook (bookmarks or a conclusion). */
function sanitizeInvestigation(inv) {
  if (!inv || typeof inv !== 'object') return null
  const has = (inv.bookmarks?.length || String(inv.conclusion || '').trim()
    || inv.unresolved_questions?.length)
  if (!has) return null
  try {
    return JSON.parse(dumpInvestigation(inv))
  } catch {
    return null
  }
}

export function buildTabStateByTraceName(tabs) {
  const out = {}
  for (const tab of tabs || []) {
    if (!tab?.key || !tab.trace) continue
    const snap = snapshotTabState(tab)
    if (snap) out[tab.key] = snap
  }
  return out
}

export function applyTabState(tab, state) {
  if (!tab || !state) return
  tab.tagRepresentations = sanitizeTagRepresentations(state.tagRepresentations)
  const vp = sanitizeViewport(state.timelineViewport)
  if (vp) Object.assign(tab.timelineViewport, vp)
  const curs = sanitizeCursors(state.cursors)
  if (curs) tab.cursors = curs
  tab.marks = sanitizeMarks(state.marks)
  if (state.markNextId != null) {
    const mid = Number.parseInt(state.markNextId, 10)
    tab.markNextId = Number.isFinite(mid) ? mid : tab.markNextId
  }
  tab.findQuery = typeof state.findQuery === 'string' ? state.findQuery : ''
  tab.findMode = state.findMode ?? 'contains'
  tab.pinnedHighlightKey = state.pinnedHighlightKey ?? null
  tab.highlightSegment = state.highlightSegment ?? null
  if (state.cpuLoadExpanded != null) tab.cpuLoadExpanded = !!state.cpuLoadExpanded
  if (state.scopeToCursors != null) tab.scopeToCursors = !!state.scopeToCursors
  if (state.openPlot !== undefined) tab.openPlot = sanitizeOpenPlot(state.openPlot)
  if (state.investigation && typeof state.investigation === 'object') {
    tab.investigation = loadInvestigation(state.investigation)
  }
  applyTabFilters(tab, sanitizeTabFilters(state))
}

/** Merge legacy tabFiltersByTraceName into tabStateByTraceName on load. */
function mergeLegacyTabFilters(tabStateByTraceName, tabFiltersByTraceName) {
  const out = { ...(tabStateByTraceName || {}) }
  if (!tabFiltersByTraceName) return out
  for (const [name, filters] of Object.entries(tabFiltersByTraceName)) {
    if (!out[name]) {
      const f = sanitizeTabFilters(filters)
      if (f) out[name] = f
    }
  }
  return out
}

export function buildSessionSnapshot({ timelineOptions, layout, tabs, activeTabId, aiCase = null, findingsTriage = null }) {
  const loaded = (tabs || []).filter(t => t?.trace)
  const activeTab = loaded.find(t => t.id === activeTabId) ?? loaded[0] ?? null
  const tabStateByTraceName = buildTabStateByTraceName(loaded)
  return {
    version: 2,
    timelineOptions: {
      viewMode: timelineOptions.viewMode,
      orientation: timelineOptions.orientation,
      showGrid: timelineOptions.showGrid,
      showSti: timelineOptions.showSti,
      showCpuLoad: timelineOptions.showCpuLoad,
      darkMode: timelineOptions.darkMode,
    },
    layout: layout ? { ...layout } : null,
    openTabs: loaded.map(t => ({ key: t.key, name: t.name })),
    activeTabKey: activeTab?.key ?? null,
    // By trace key (utils/traceKey.js), not only by name.
    tabStateByTraceName,
    aiCase: aiCase || null,
    findingsTriage: findingsTriage || null,
  }
}

/** True when some of the trace lies in the viewport, however far it is zoomed in. */
export function viewportOverlapsTrace(vp, trace) {
  if (!vp || !trace) return false
  const { lo, hi } = traceTimeWindow(trace)
  return vp.timeEnd > vp.timeStart && vp.timeStart < hi && vp.timeEnd > lo
}

/** True when saved viewport has a real zoom/pan window for this trace. */
export function isRestorableViewport(vp, trace) {
  // 0..1 is the placeholder of a tab whose timeline was never shown.
  if (vp?.timeStart === 0 && vp.timeEnd === 1) return false
  return viewportOverlapsTrace(vp, trace)
}

/** Previous first-run default before the 3-column AI template width. */
const LEGACY_RIGHT_PANEL_DEFAULT_W = 330

export function applySavedLayout(layout, targets, defaults = {}) {
  if (!layout || !targets) return
  const { rightPanelWidth, cpuLoadPaneHeight, sectionHeights } = layout
  if (rightPanelWidth != null && targets.rightPanelWidth) {
    // Upgrade the old first-run default so 3-column AI templates fit.
    const nextDefault = defaults.rightPanelWidth
    const w = Number(rightPanelWidth)
    targets.rightPanelWidth.value =
      Number.isFinite(w) && w === LEGACY_RIGHT_PANEL_DEFAULT_W && nextDefault != null
        ? nextDefault
        : rightPanelWidth
  }
  if (cpuLoadPaneHeight != null && targets.cpuLoadPaneHeight) {
    targets.cpuLoadPaneHeight.value = cpuLoadPaneHeight
  }
  if (cpuLoadPaneHeight != null && targets.setCpuLoadUserSized) {
    targets.setCpuLoadUserSized(true)
  }
  if (sectionHeights && targets.sectionHeights) {
    Object.assign(targets.sectionHeights.value, sectionHeights)
  }
}
