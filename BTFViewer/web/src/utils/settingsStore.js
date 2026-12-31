/** Persistent web viewer settings (localStorage). Defaults live in ``src/config.js``. */
import {
  COLORBLIND_SAFE,
  CPU_BUDGET_PCT,
  CPU_LOAD_ROW_H,
  DARK_MODE,
  DEFAULT_MAX_CURSORS,
  FONT_SIZE,
  HOVER_HIGHLIGHT,
  LABEL_WIDTH,
  MAX_CURSORS,
  ORIENTATION,
  ROW_GAP,
  ROW_HEIGHT,
  SHOW_AI,
  SHOW_CPU_LOAD,
  SHOW_FIND,
  SHOW_GRID,
  SHOW_LEGEND,
  SHOW_MARKS,
  SHOW_STATS,
  SHOW_STI,
  STI_LINE_STYLE,
  STI_ROW_H,
  STI_WAVEFORM_H,
  TIME_DECIMALS,
  TIMESCALE_PER_PX_DEFAULT,
  UI_FONT_SIZE,
  VIEW_MODE,
} from '../config.js'
import { mergeChanged } from './storedMerge.js'
import { syncTimelineLayoutFromSettings } from './timelineLayout.js'
import { compactCursorSlots } from './cursorSlots.js'
import {
  STATS_SECTION_ORDER_VERSION, normalizeStatsPins, normalizeStatsSectionOrder, statsSectionOrderFromSettings,
  mergeSectionCollapsed, defaultSectionCollapsed,
} from './statsPins.js'
import {
  AI_PRESETS,
  DEFAULT_AI_PRESET,
  DEFAULT_AI_RESPONSE_LANGUAGE,
  migrateAiSettings,
  normalizeAiAuthMode,
  normalizeAiPreset,
  parseAiTlsVerify,
  parseExtraAiPresets,
  sanitizeAiPresetId,
  aiPresetDisplayLabel,
  sanitizeAiTemplateUsage,
  sanitizeRecentAiTemplates,
} from './aiClient.js'
import {
  CI_SPLIT_RATIO,
  CI_TREE_COL_MIN,
  CI_TREE_NUM_W,
  corridorTreeColDefaults,
} from './migrationAnalysis.js'
import {
  dumpUserHistoricalKnowledge,
  dumpUserInvestigationTemplates,
  parseUserHistoricalKnowledge,
  parseUserInvestigationTemplates,
  clampAiSplitBottom,
  DEFAULT_AI_CONTEXT_MODE,
  normalizeAiContextMode,
} from './aiCase.js'
import { upgradeBaselineProfile } from './aiInvestigation.js'

const SETTINGS_KEY = 'btf-viewer-settings-v1'
// Separate key: baseline profiles grow with usage and are not GUI prefs.
const AI_BASELINE_KEY = 'btf-viewer-ai-baseline-v1'
const AI_USER_TEMPLATES_KEY = 'btf-viewer-ai-user-templates-v1'
const AI_USER_KNOWLEDGE_KEY = 'btf-viewer-ai-user-knowledge-v1'
const AI_SPLIT_BOTTOM_KEY = 'btf-viewer-ai-split-bottom-v1'
export const AI_EXPERIMENT_OUTCOMES_KEY = 'btf-experiment-outcomes'
export const AI_INVESTIGATION_MEMORY_KEY = 'btf-investigation-memory'
// Dynamic AI template row history — ids/counts only, never prompts or trace data.
// Desktop mirrors these under `[ai] recent_templates` / `[ai] template_usage`.
const AI_RECENT_TEMPLATES_KEY = 'btf.ai.recentTemplates'
const AI_TEMPLATE_USAGE_KEY = 'btf.ai.templateUsage'
const AI_TEMPLATE_HISTORY_VERSION = 1

export { MAX_CURSORS }

export const DEFAULT_SETTINGS = {
  darkMode: DARK_MODE,
  colorblindSafe: COLORBLIND_SAFE,
  labelFontSize: FONT_SIZE,
  uiFontSize: UI_FONT_SIZE,
  showLegend: SHOW_LEGEND,
  showStats: SHOW_STATS,
  showMarks: SHOW_MARKS,
  showFind: SHOW_FIND,
  showCpuLoad: SHOW_CPU_LOAD,
  showSti: SHOW_STI,
  showGrid: SHOW_GRID,
  showIncidentOverlay: false,
  linkCompareViewports: false,
  hoverHighlight: HOVER_HIGHLIGHT,
  viewMode: VIEW_MODE,
  orientation: ORIENTATION,
  labelWidth: LABEL_WIDTH,
  rowHeight: ROW_HEIGHT,
  rowGap: ROW_GAP,
  stiRowH: STI_ROW_H,
  stiWaveformH: STI_WAVEFORM_H,
  stiLineStyle: STI_LINE_STYLE,
  timescalePerPxDefault: TIMESCALE_PER_PX_DEFAULT,
  maxCursors: DEFAULT_MAX_CURSORS,
  cpuLoadRowH: CPU_LOAD_ROW_H,
  cpuBudgetPct: CPU_BUDGET_PCT,
  taskDeadlines: {},
  timeDecimals: TIME_DECIMALS,
  statsPinnedSections: [],
  statsSectionOrder: [],
  statsSectionCollapsed: defaultSectionCollapsed(),
  showAi: SHOW_AI,
  aiEnabled: true,
  aiPreset: DEFAULT_AI_PRESET,
  // Per-preset base URL / model / API key; empty means "preset default".
  aiPresets: Object.fromEntries(
    AI_PRESETS.map((p) => (
      [p.id, { baseUrl: '', model: '', apiKey: '', apiKeyEnv: '', authMode: '', tlsVerify: true }]
    )),
  ),
  aiResponseLanguage: DEFAULT_AI_RESPONSE_LANGUAGE,
  aiRedactTaskNames: false,
  aiTraceSensitive: false,
  aiContextMode: DEFAULT_AI_CONTEXT_MODE,
  aiExtraPresets: [],
  /** Step 3: dismissible first-run guidance banner. */
  firstRunDismissed: false,
  inspectorSplit: [...CI_SPLIT_RATIO],
  inspectorTreeCols: corridorTreeColDefaults(),
}

/** Per-preset AI fields, migrating any pre-preset settings on the way. */
function normalizeAiPresetSettings(s) {
  const migrated = migrateAiSettings(s) || {}
  const stored = { ...(s.aiPresets || {}) }
  for (const [pid, vals] of Object.entries(migrated.aiPresets || {})) {
    stored[pid] = { ...(stored[pid] || {}), ...vals }
  }
  const extra = parseExtraAiPresets(s.aiExtraPresets)
  const seen = new Set(extra.map((e) => e.id))
  for (const pid of Object.keys(stored)) {
    const id = sanitizeAiPresetId(pid)
    if (id && !AI_PRESETS.some((p) => p.id === id) && !seen.has(id)) {
      extra.push({ id, label: aiPresetDisplayLabel(id) })
      seen.add(id)
    }
  }
  const out = {}
  const catalog = [
    ...AI_PRESETS,
    ...extra.map((e) => ({ id: e.id, label: e.label, baseUrl: '', model: '' })),
  ]
  for (const preset of catalog) {
    const v = stored[preset.id] || {}
    const baseUrl = String(v.baseUrl || '').trim().replace(/\/+$/, '')
    out[preset.id] = {
      baseUrl,
      model: String(v.model || '').trim(),
      apiKey: String(v.apiKey || '').trim(),
      apiKeyEnv: String(v.apiKeyEnv || '').trim(),
      authMode: normalizeAiAuthMode(v.authMode, {
        presetId: preset.id,
        baseUrl: baseUrl || preset.baseUrl,
      }),
      tlsVerify: parseAiTlsVerify(v.tlsVerify, true),
    }
  }
  return { presets: out, preset: migrated.aiPreset || '', extraPresets: extra }
}

function clampInt(v, lo, hi, fallback) {
  const n = Number.parseInt(v, 10)
  if (!Number.isFinite(n)) return fallback
  return Math.max(lo, Math.min(hi, n))
}

function clampFloat(v, lo, hi, fallback) {
  const n = Number.parseFloat(v)
  if (!Number.isFinite(n)) return fallback
  return Math.max(lo, Math.min(hi, n))
}

/** @returns {typeof DEFAULT_SETTINGS} */
export function normalizeSettings(raw) {
  const s = { ...DEFAULT_SETTINGS, ...(raw && typeof raw === 'object' ? raw : {}) }
  // Migration reads the raw object: merged defaults would mask "never set".
  const ai = normalizeAiPresetSettings(raw && typeof raw === 'object' ? raw : {})
  return {
    darkMode: !!s.darkMode,
    colorblindSafe: !!s.colorblindSafe,
    labelFontSize: clampInt(s.labelFontSize, 6, 24, DEFAULT_SETTINGS.labelFontSize),
    uiFontSize: clampInt(s.uiFontSize, 8, 18, DEFAULT_SETTINGS.uiFontSize),
    showLegend: s.showLegend !== false,
    showStats: s.showStats !== false,
    showMarks: s.showMarks !== false,
    showFind: s.showFind !== false,
    showCpuLoad: s.showCpuLoad !== false,
    showSti: s.showSti !== false,
    showGrid: !!s.showGrid,
    showIncidentOverlay: !!s.showIncidentOverlay,
    linkCompareViewports: !!s.linkCompareViewports,
    hoverHighlight: !!s.hoverHighlight,
    viewMode: s.viewMode === 'core' ? 'core' : 'task',
    orientation: s.orientation === 'v' ? 'v' : 'h',
    labelWidth: clampInt(s.labelWidth, 60, 600, DEFAULT_SETTINGS.labelWidth),
    rowHeight: clampInt(s.rowHeight, 12, 60, DEFAULT_SETTINGS.rowHeight),
    rowGap: clampInt(s.rowGap, 0, 20, DEFAULT_SETTINGS.rowGap),
    stiRowH: clampInt(s.stiRowH, 12, 60, DEFAULT_SETTINGS.stiRowH),
    stiWaveformH: clampInt(s.stiWaveformH, 40, 300, DEFAULT_SETTINGS.stiWaveformH),
    stiLineStyle: s.stiLineStyle === 'step' ? 'step' : 'linear',
    timescalePerPxDefault: clampFloat(
      s.timescalePerPxDefault, 0.5, 200, DEFAULT_SETTINGS.timescalePerPxDefault),
    maxCursors: clampInt(s.maxCursors, 4, MAX_CURSORS, DEFAULT_SETTINGS.maxCursors),
    cpuLoadRowH: clampInt(s.cpuLoadRowH, 16, 120, DEFAULT_SETTINGS.cpuLoadRowH),
    cpuBudgetPct: clampFloat(s.cpuBudgetPct, 0, 100, DEFAULT_SETTINGS.cpuBudgetPct),
    taskDeadlines: (s.taskDeadlines && typeof s.taskDeadlines === 'object') ? { ...s.taskDeadlines } : {},
    timeDecimals: clampInt(s.timeDecimals, 0, 9, DEFAULT_SETTINGS.timeDecimals),
    statsPinnedSections: normalizeStatsPins(s.statsPinnedSections),
    statsSectionOrder: normalizeStatsSectionOrder(s.statsSectionOrder),
    statsSectionOrderVersion: STATS_SECTION_ORDER_VERSION,
    statsSectionCollapsed: mergeSectionCollapsed(s.statsSectionCollapsed),
    showAi: s.showAi !== false,
    aiEnabled: s.aiEnabled !== false,
    aiPreset: normalizeAiPreset(ai.preset || s.aiPreset || DEFAULT_AI_PRESET),
    aiPresets: ai.presets,
    aiExtraPresets: ai.extraPresets || [],
    aiResponseLanguage: String(s.aiResponseLanguage || DEFAULT_SETTINGS.aiResponseLanguage).trim()
      || DEFAULT_SETTINGS.aiResponseLanguage,
    aiRedactTaskNames: !!s.aiRedactTaskNames,
    aiTraceSensitive: !!s.aiTraceSensitive,
    aiContextMode: normalizeAiContextMode(s.aiContextMode),
    inspectorSplit: normalizeInspectorSplit(s.inspectorSplit),
    inspectorTreeCols: normalizeInspectorTreeCols(s.inspectorTreeCols),
  }
}

/**
 * The numbers of a form that are not in their range, such as the "1" on the
 * way to "16". They stay as they are while they are being typed.
 * @returns {string[]} their keys
 */
export function unfinishedNumbers(draft) {
  const s = normalizeSettings(draft)
  return Object.keys(s).filter((k) => typeof s[k] === 'number' && draft[k] !== s[k])
}

/** What a form shows so far: an unfinished number does not count, `shown` has the last one that did. */
export function settingsWhileTyping(draft, shown) {
  const s = normalizeSettings(draft)
  for (const k of unfinishedNumbers(draft)) s[k] = shown[k]
  return s
}

/**
 * What of `incoming` goes into the form: what is another setting than the one
 * already there. A text such as "http:/" on the way to "http://host" is stored
 * without its last slash; the preview of it must not take the slash from the field.
 * The cursor limit is not previewed, so the old one must not come back either.
 */
export function settingsForDraft(draft, incoming) {
  const now = normalizeSettings(draft)
  const typing = new Set([...unfinishedNumbers(draft), 'maxCursors'])
  return Object.fromEntries(Object.entries(normalizeSettings(incoming))
    .filter(([k, v]) => !typing.has(k) && JSON.stringify(v) !== JSON.stringify(now[k])))
}

/** The numbers to put in their place once typing is done: the nearest one allowed, or for none the last. */
export function finishedNumbers(draft, shown) {
  const s = normalizeSettings(draft)
  return Object.fromEntries(unfinishedNumbers(draft)
    .map((k) => [k, Number.isFinite(Number.parseFloat(draft[k])) ? s[k] : shown[k]]))
}

/** Pane flex/pixel weights. Drag produces fractions; parseInt would reset to 1:2:1. */
export function normalizeInspectorSplit(v) {
  const fb = [...CI_SPLIT_RATIO]
  if (!Array.isArray(v) || v.length !== 3) return fb
  const out = v.map((n) => {
    const x = Number(n)
    return Number.isFinite(x) && x > 0 ? Math.min(8000, x) : 0
  })
  return out.every((n) => n > 0) ? out : fb
}

function normalizeInspectorTreeCols(v) {
  const fb = corridorTreeColDefaults()
  if (!Array.isArray(v) || v.length !== fb.length) return fb
  return v.map((n, i) => clampInt(n, CI_TREE_COL_MIN, 800, fb[i] || CI_TREE_NUM_W))
}

/** The settings as this window last read or wrote them (a copy). */
let _lastSettings = null

/** The settings in the text that localStorage has. */
function settingsFromStorage(raw) {
  const stored = raw ? JSON.parse(raw) : null
  return {
    ...normalizeSettings(stored),
    statsSectionOrder: statsSectionOrderFromSettings(stored?.statsSectionOrder, stored?.statsSectionOrderVersion),
  }
}

export function loadSettings() {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY)
    const settings = settingsFromStorage(raw)
    _lastSettings = JSON.parse(JSON.stringify(settings))
    return settings
  } catch {
    return { ...DEFAULT_SETTINGS }
  }
}

/** Save what this window changed; another window may have changed the rest. */
export function saveSettings(settings) {
  try {
    const now = normalizeSettings(settings)
    let stored = {}
    try {
      const raw = _lastSettings && localStorage.getItem(SETTINGS_KEY)
      if (raw) stored = settingsFromStorage(raw)
    } catch {
      /* damaged: written anew */
    }
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(mergeChanged(stored, _lastSettings, now)))
    _lastSettings = JSON.parse(JSON.stringify(now))
  } catch {
    /* quota / private mode */
  }
}

export function applySettingsToRuntime(settings) {
  const s = normalizeSettings(settings)
  syncTimelineLayoutFromSettings(s)
  if (typeof document !== 'undefined') applyUiFontSize(document, s.uiFontSize)
  return s
}

export function applyUiFontSize(doc, size) {
  const style = doc.documentElement.style
  style.setProperty('--ui-font-size', `${size}px`)
  style.setProperty('--type-section', `${Math.round(size * 1.05)}px`)
  style.setProperty('--type-body', `${size}px`)
  style.setProperty('--type-meta', `${Math.max(11, Math.round(size * 0.92))}px`)
}

/** Format taskDeadlines map for the Settings Display textarea. */
export function formatDeadlinesText(map) {
  if (!map || typeof map !== 'object') return ''
  return Object.entries(map)
    .map(([k, v]) => `${k}=${v}`)
    .join('\n')
}

/**
 * Parse "TaskName=ns" lines from the Settings Display textarea.
 * Incomplete lines (no `=value` yet) are ignored so live preview can run
 * without wiping in-progress edits.
 */
export function parseDeadlinesText(text) {
  const out = {}
  for (const line of String(text || '').split(/\r?\n/)) {
    const t = line.trim()
    if (!t || t.startsWith('#')) continue
    const eq = t.indexOf('=')
    if (eq <= 0) continue
    const key = t.slice(0, eq).trim()
    const val = Number.parseInt(t.slice(eq + 1).trim(), 10)
    if (key && Number.isFinite(val) && val > 0) out[key] = val
  }
  return out
}

/**
 * Whether the deadlines textarea should be replaced from props.
 * Returns false when the only change is a live-preview round-trip of the
 * same parsed map — so typing incomplete lines is not wiped.
 */
export function shouldReplaceDeadlinesText(currentText, incomingMap) {
  const incoming = formatDeadlinesText(incomingMap)
  const currentParsed = formatDeadlinesText(parseDeadlinesText(currentText))
  return incoming !== currentParsed
}

/** Historical per-task baseline profile (see aiInvestigation.js updateBaselineProfile). */
export function loadAiBaselineProfile() {
  try {
    const raw = localStorage.getItem(AI_BASELINE_KEY)
    const data = raw ? JSON.parse(raw) : null
    return (data && typeof data === 'object') ? upgradeBaselineProfile(data) : {}
  } catch {
    return {}
  }
}

/** False when the browser could not store it. */
export function saveAiBaselineProfile(profile) {
  try {
    localStorage.setItem(AI_BASELINE_KEY, JSON.stringify(profile || {}))
    return true
  } catch {
    /* quota / private mode */
    return false
  }
}

/** User-saved investigation sequences (More → Investigations). */
export function loadAiUserInvestigationTemplates() {
  try {
    const raw = localStorage.getItem(AI_USER_TEMPLATES_KEY)
    return parseUserInvestigationTemplates(raw || '[]')
  } catch {
    return []
  }
}

export function saveAiUserInvestigationTemplates(items) {
  try {
    localStorage.setItem(
      AI_USER_TEMPLATES_KEY,
      dumpUserInvestigationTemplates(items),
    )
  } catch {
    /* quota / private mode */
  }
}

export function loadAiUserHistoricalKnowledge() {
  try {
    const raw = localStorage.getItem(AI_USER_KNOWLEDGE_KEY)
    return parseUserHistoricalKnowledge(raw || '[]')
  } catch {
    return []
  }
}

export function saveAiUserHistoricalKnowledge(items) {
  try {
    localStorage.setItem(
      AI_USER_KNOWLEDGE_KEY,
      dumpUserHistoricalKnowledge(items),
    )
  } catch {
    /* quota / private mode */
  }
}

/** Recent AI template ids for the dynamic chip row (newest first, max 5). */
export function loadAiRecentTemplates() {
  try {
    const raw = localStorage.getItem(AI_RECENT_TEMPLATES_KEY)
    const data = raw ? JSON.parse(raw) : null
    return sanitizeRecentAiTemplates(data?.items)
  } catch {
    return []
  }
}

export function saveAiRecentTemplates(items) {
  try {
    localStorage.setItem(AI_RECENT_TEMPLATES_KEY, JSON.stringify({
      version: AI_TEMPLATE_HISTORY_VERSION,
      items: sanitizeRecentAiTemplates(items),
    }))
  } catch {
    /* quota / private mode */
  }
}

/** Per-template launch counts used to rank the dynamic chip row. */
export function loadAiTemplateUsage() {
  try {
    const raw = localStorage.getItem(AI_TEMPLATE_USAGE_KEY)
    const data = raw ? JSON.parse(raw) : null
    return sanitizeAiTemplateUsage(data?.counts)
  } catch {
    return {}
  }
}

export function saveAiTemplateUsage(counts) {
  try {
    localStorage.setItem(AI_TEMPLATE_USAGE_KEY, JSON.stringify({
      version: AI_TEMPLATE_HISTORY_VERSION,
      counts: sanitizeAiTemplateUsage(counts),
    }))
  } catch {
    /* quota / private mode */
  }
}

/** Drop the dynamic template row history (ids/counts only). Also called by clearAiPersistentState(). */
export function clearAiTemplateHistory() {
  try {
    localStorage.removeItem(AI_RECENT_TEMPLATES_KEY)
    localStorage.removeItem(AI_TEMPLATE_USAGE_KEY)
  } catch {
    /* quota / private mode */
  }
}

/**
 * Wipe every BTFViewer-owned AI personalization/history key that lives
 * outside the main settings object (btf-viewer-settings-v1): baseline
 * profile, user templates/knowledge, recorded experiments, investigation
 * memory, split position, and template MRU/usage.
 * Called by Reset to Defaults. Never touches unrelated localStorage entries.
 * Keep in sync with Desktop's `clear_section("ai")` +
 * `_clear_template_history()` / `_restore_ai_split()` in mainwindow.py.
 */
export function clearAiPersistentState() {
  try {
    localStorage.removeItem(AI_BASELINE_KEY)
    localStorage.removeItem(AI_USER_TEMPLATES_KEY)
    localStorage.removeItem(AI_USER_KNOWLEDGE_KEY)
    localStorage.removeItem(AI_SPLIT_BOTTOM_KEY)
    localStorage.removeItem(AI_EXPERIMENT_OUTCOMES_KEY)
    localStorage.removeItem(AI_INVESTIGATION_MEMORY_KEY)
  } catch {
    /* quota / private mode */
  }
  clearAiTemplateHistory()
}

export function loadAiSplitBottom() {
  try {
    return clampAiSplitBottom(localStorage.getItem(AI_SPLIT_BOTTOM_KEY))
  } catch {
    return clampAiSplitBottom(0)
  }
}

export function saveAiSplitBottom(px) {
  try {
    localStorage.setItem(AI_SPLIT_BOTTOM_KEY, String(clampAiSplitBottom(px)))
  } catch {
    /* quota / private mode */
  }
}

/** Resize every tab's cursor array to match maxCursors. The oldest cursors over the limit go. */
export function resizeTabCursors(tabs, maxCursors) {
  const max = clampInt(maxCursors, 4, MAX_CURSORS, DEFAULT_SETTINGS.maxCursors)
  for (const tab of tabs || []) {
    const cur = Array.isArray(tab.cursors) ? [...tab.cursors] : []
    if (cur.length < max) {
      tab.cursors = [...cur, ...Array(max - cur.length).fill(null)]
    } else if (cur.length > max) {
      tab.cursors = compactCursorSlots(cur.filter(c => c != null).slice(-max), max)
    }
  }
}
