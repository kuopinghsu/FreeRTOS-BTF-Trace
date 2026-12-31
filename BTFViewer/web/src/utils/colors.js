/**
 * colors.js – Task and core colour helpers.
 *
 * Mirrors the colour logic in btf_viewer.py:
 *   _PALETTE, _CORE_PALETTE, _CORE_TINTS, _SPECIAL_COLORS, _STI_COLORS
 *   and the CRC32-hash task colour assignment.
 */

// 16-colour cycle for tasks (matches Python _PALETTE).
const PALETTE = [
  '#4E9AF1', '#F1884E', '#4EF188', '#F14E9A',
  '#9A4EF1', '#F1D94E', '#4EF1D9', '#F14E4E',
  '#88C057', '#C057C0', '#57C0C0', '#C09057',
  '#7B68EE', '#EE687B', '#68EE7B', '#EEB468',
]

// Okabe-Ito palette — distinguishable for deuteranopia / protanopia.
const PALETTE_COLORBLIND = [
  '#0072B2', '#E69F00', '#009E73', '#CC79A7',
  '#56B4E9', '#D55E00', '#F0E442', '#000000',
]

// Same palette, black swapped for white — pure black is invisible against a
// dark timeline/CPU-load background, so dark mode needs its own variant.
const PALETTE_COLORBLIND_DARK = [...PALETTE_COLORBLIND.slice(0, -1), '#FFFFFF']

let _colorblindActive = false
let _darkModeActive = true

/** Switch task palette to/from Okabe-Ito (desktop parity). */
export function setColorblindMode(enabled) {
  _colorblindActive = !!enabled
}

export function isColorblindMode() {
  return _colorblindActive
}

/** Track the active theme so the colorblind palette can swap black/white. */
export function setDarkMode(enabled) {
  _darkModeActive = !!enabled
}

function _activeColorblindPalette() {
  return _darkModeActive ? PALETTE_COLORBLIND_DARK : PALETTE_COLORBLIND
}

// Per-core header / dot colours.
const CORE_PALETTE = [
  '#FF9933', '#33BBFF', '#66FF88', '#FF66AA',
  '#FFEE44', '#BB77FF', '#44FFEE', '#FF5555',
  '#AADDFF', '#FFBB55', '#88FF44', '#FF88DD',
  '#55DDBB', '#FFAA77', '#99BBFF', '#DDFF77',
]

// Alpha tints applied on top of task colours to hint which core ran a segment.
// Format: [r, g, b, a] (0-255).
const CORE_TINTS = {
  'Core_0': [255, 255, 255,  0],   // no tint
  'Core_1': [  0,   0,  40, 40],   // subtle blue
  'Core_2': [  0,  40,   0, 40],   // subtle green
  'Core_3': [ 40,   0,   0, 40],   // subtle red
  'Core_?': [ 60,  60,  60, 60],   // grey for unknown
}

// Colour overrides for specific task names.
const SPECIAL_COLORS = {
  'TICK': '#E8C84A',
  'IDLE': '#808080',
}

// Fixed colours for well-known STI notes.
const STI_COLORS = {
  'take_mutex':   '#E05050',
  'give_mutex':   '#50C050',
  'create_mutex': '#5080E0',
  'trigger':      '#C08030',
}

// Auto-assigned colours for unknown STI notes and channels. Same 16 entries
// and order as desktop timeline_util._STI_PALETTE (crc32 % 16 must match).
const STI_PALETTE = [
  '#FF6B6B', '#6BCB77', '#4D96FF', '#FFD93D',
  '#C77DFF', '#FF9A3C', '#00C9A7', '#F72585',
  '#48CAE4', '#E9C46A', '#A8DADC', '#E76F51',
  '#B7E4C7', '#CDB4DB', '#FFAFCC', '#BDE0FE',
]

// IDLE grey shades, indexed by task id (else IDLE name suffix), as desktop.
const IDLE_GREYS = [180, 160, 140, 120, 100, 80]

// ---- CRC32 -----------------------------------------------------------------
// Used to deterministically assign palette indices to task names.
// This is a simple table-driven CRC32 (same algorithm as Python's zlib.crc32).

const CRC32_TABLE = (() => {
  const t = new Uint32Array(256)
  for (let i = 0; i < 256; i++) {
    let c = i
    for (let j = 0; j < 8; j++) {
      c = (c & 1) ? (0xEDB88320 ^ (c >>> 1)) : (c >>> 1)
    }
    t[i] = c
  }
  return t
})()

const _utf8Encoder = new TextEncoder()

function crc32(str) {
  return crc32Bytes(_utf8Encoder.encode(str))
}

export function crc32Bytes(bytes) {
  let crc = 0xFFFFFFFF
  for (let i = 0; i < bytes.length; i++) {
    crc = CRC32_TABLE[(crc ^ bytes[i]) & 0xFF] ^ (crc >>> 8)
  }
  return (crc ^ 0xFFFFFFFF) >>> 0
}

// ---- Task display-name helpers --------------------------------------------

const TASK_BRACKET_RE = /^\[((?:0[xX][0-9a-fA-F]+|\d+))\/((?:0[xX][0-9a-fA-F]+|\d+))\](.+)$/
const TASK_SUFFIX_BRACKET_RE = /^(.+?)\[((?:0[xX][0-9a-fA-F]+|\d+))\]$/
const TASK_SUFFIX_PAREN_RE = /^(.+?)\(((?:0[xX][0-9a-fA-F]+|\d+))\)$/
// Matches: idle, idle0, idle 0, idle(0x...), idle 0(0x...), idle0(0x...)
const IDLE_RE = /^idle(?:\s*(\d+))?\s*(?:\((?:0[xX][0-9a-fA-F]+|\d+)\))?$/i

function parseIntToken(s, defaultValue = 0) {
  const n = tryParseBtfInt(s)
  return n == null ? defaultValue : n
}

/** Parse a BTF integer token that may be decimal or ``0x`` / ``+0x`` / ``-0x`` hex. */
export function tryParseBtfInt(s) {
  const t = String(s ?? '').trim()
  if (!t) return null
  if (/^[-+]?\d+$/.test(t)) {
    const n = Number(t)
    return Number.isSafeInteger(n) ? n : null
  }
  if (/^[-+]?0[xX][0-9a-fA-F]+$/.test(t)) {
    const n = Number.parseInt(t, 16)
    return Number.isFinite(n) ? n : null
  }
  return null
}

/**
 * True when *s* is a well-formed BTF integer (decimal or 0x hex) whose value
 * a JS number cannot hold exactly (|n| > 2^53 − 1). `tryParseBtfInt` returns
 * null for such decimals but a rounded number for such hex tokens.
 */
export function isUnsafeBtfInt(s) {
  const t = String(s ?? '').trim()
  let big
  if (/^[-+]?\d+$/.test(t)) big = BigInt(t.replace(/^\+/, ''))
  else if (/^[-+]?0[xX][0-9a-fA-F]+$/.test(t)) {
    const neg = t.startsWith('-')
    big = BigInt(t.replace(/^[-+]/, ''))
    if (neg) big = -big
  } else return false
  const max = BigInt(Number.MAX_SAFE_INTEGER)
  return big > max || big < -max
}

/** Canonical sync-object pointer key (lowercase ``0x…``) from decimal or hex. */
export function normalizeSyncPtr(raw) {
  const n = tryParseBtfInt(raw == null || raw === '' ? '0' : raw)
  if (n == null) return '0x0'
  return `0x${(n >>> 0).toString(16)}`
}

export { parseIntToken }

function formatIntTokenDisplay(token, value) {
  if (/^0[xX]/.test(token)) return `0x${value.toString(16).toUpperCase()}`
  return String(value)
}

function taskIdDisplayString(raw, taskId) {
  for (const re of [TASK_BRACKET_RE, TASK_SUFFIX_BRACKET_RE, TASK_SUFFIX_PAREN_RE]) {
    const m = re.exec(raw)
    if (m) return formatIntTokenDisplay(m[2], taskId)
  }
  return String(taskId)
}

export function isIdleTaskName(name) {
  return IDLE_RE.test(name)
}

function idleTaskIndex(name) {
  const m = IDLE_RE.exec(name)
  if (m && m[1]) return parseInt(m[1], 10)
  return 0
}

function normalizeIdleName(name) {
  const m = IDLE_RE.exec(name)
  if (m) return m[1] ? `idle${m[1]}` : 'idle'
  return name
}

/**
 * Parse a raw BTF task name into { coreId, taskId, name }.
 * Supported: [core/id]name, name[id], name(id). IDLE left unparsed.
 */
export function parseTaskName(raw) {
  if (IDLE_RE.test(raw)) return { coreId: null, taskId: null, name: raw }
  let m = TASK_BRACKET_RE.exec(raw)
  if (m) {
    return {
      coreId: parseIntToken(m[1]),
      taskId: parseIntToken(m[2]),
      name: m[3].trim(),
    }
  }
  m = TASK_SUFFIX_BRACKET_RE.exec(raw)
  if (m) {
    return { coreId: null, taskId: parseIntToken(m[2]), name: m[1].trim() }
  }
  m = TASK_SUFFIX_PAREN_RE.exec(raw)
  if (m) {
    return { coreId: null, taskId: parseIntToken(m[2]), name: m[1].trim() }
  }
  return { coreId: null, taskId: null, name: raw }
}

/**
 * Look up the representative raw BTF name for a merge key.
 * taskRepr may be a Map (parser) or plain object (legacy).
 */
export function taskReprGet(traceOrRepr, mk) {
  const repr = traceOrRepr?.taskRepr ?? traceOrRepr
  if (!repr) return null
  if (typeof repr.get === 'function') return repr.get(mk) ?? null
  return repr[mk] ?? null
}

/**
 * Display label from an internal merge key when no taskRepr entry exists.
 * Merge keys use the encoding \\0taskId\\0name (see taskMergeKey).
 */
export function displayNameFromMergeKey(mergeKey) {
  if (!mergeKey) return ''
  if (mergeKey.charCodeAt(0) === 0) {
    const sep = mergeKey.indexOf('\x00', 1)
    if (sep > 0) {
      const taskId = mergeKey.slice(1, sep)
      const name = mergeKey.slice(sep + 1)
      if (name === 'TICK') return name
      if (isIdleTaskName(name)) return normalizeIdleName(name)
      return `${name}[${taskId}]`
    }
  }
  return taskDisplayName(mergeKey)
}

/** Human-readable task label from trace + merge key. */
export function taskLabelForMergeKey(trace, mk) {
  const raw = taskReprGet(trace, mk)
  if (raw) return taskDisplayName(raw)
  return displayNameFromMergeKey(mk)
}

/**
 * Short display name: 'Name[id]' for regular tasks; bare name for IDLE/TICK.
 * Merge-key strings (\\0taskId\\0name) match Desktop `_task_display_name`.
 */
export function taskDisplayName(raw) {
  if (raw && raw.charCodeAt(0) === 0) {
    return displayNameFromMergeKey(raw)
  }
  if (IDLE_RE.test(raw)) return normalizeIdleName(raw)
  const { taskId, name } = parseTaskName(raw)
  if (isIdleTaskName(name)) return normalizeIdleName(name)
  if (taskId !== null && name !== 'TICK') {
    return `${name}[${taskIdDisplayString(raw, taskId)}]`
  }
  return name
}

/**
 * Stable merge key that ignores core_id.
 * '[0/1]MyTask' and '[1/1]MyTask' return the same key.
 */
export function taskMergeKey(raw) {
  const { taskId, name } = parseTaskName(raw)
  if (taskId !== null) return `\x00${taskId}\x00${name}`
  return raw
}

/**
 * Sorting key: user tasks (1) → IDLE (2) → TICK (3).
 */
export function taskSortKey(raw) {
  const { taskId, name } = parseTaskName(raw)
  let group = 1
  if (isIdleTaskName(name)) group = 2
  else if (name === 'TICK') group = 3
  return [group, taskId ?? 0, name]
}

/**
 * Return an opaque colour string for a task's merge key.
 * Special tasks (IDLE*, TICK) use fixed colours; others use CRC32 → palette.
 */
export function taskColor(mergeKey, repr) {
  const { taskId, name } = parseTaskName(repr || mergeKey)
  if (name === 'TICK') return SPECIAL_COLORS['TICK']
  if (isIdleTaskName(name)) {
    // Desktop _task_color: task id first, then the IDLE suffix, then 0.
    const idx = taskId != null ? taskId : idleTaskIndex(name)
    const v = IDLE_GREYS[idx % IDLE_GREYS.length]
    return `rgb(${v},${v},${v})`
  }
  const palette = _colorblindActive ? _activeColorblindPalette() : PALETTE
  const idx = crc32(mergeKey) % palette.length
  return palette[idx]
}

/**
 * Return a CSS rgba() tint string for a core name, or null for Core_0 (no tint).
 */
export function coreTint(coreName) {
  const t = (Object.hasOwn(CORE_TINTS, coreName) ? CORE_TINTS[coreName] : null) || CORE_TINTS['Core_?']
  if (t[3] === 0) return null
  return `rgba(${t[0]},${t[1]},${t[2]},${(t[3] / 255).toFixed(3)})`
}

/**
 * Return the dot/header colour for a core name (e.g. 'Core_0').
 */
export function coreColor(coreName) {
  if (coreName.startsWith('Core_')) {
    const tail = coreName.slice(5)
    const palette = _colorblindActive ? _activeColorblindPalette() : CORE_PALETTE
    if (/^\d+$/.test(tail)) return palette[parseInt(tail) % palette.length]
  }
  return '#AAAAAA'
}

// Separate caches for STI note and channel colours to avoid name collisions.
const _stiNoteCache    = new Map()
const _stiChannelCache = new Map()
let   _stiChannelIdx   = 0

/** Reset STI colour assignments between file loads. */
export function resetStiColors() {
  _stiNoteCache.clear()
  _stiChannelCache.clear()
  _stiChannelIdx = 0
}

/** Return a deterministic colour for a STI note string (CRC32 → palette). */
export function stiNoteColor(note) {
  if (Object.hasOwn(STI_COLORS, note)) return STI_COLORS[note]
  if (_stiNoteCache.has(note)) return _stiNoteCache.get(note)
  const color = STI_PALETTE[crc32(note) % STI_PALETTE.length]
  _stiNoteCache.set(note, color)
  return color
}

/** Return a colour for a STI channel (target) name. */
export function stiChannelColor(channel) {
  if (_stiChannelCache.has(channel)) return _stiChannelCache.get(channel)
  const color = STI_PALETTE[_stiChannelIdx % STI_PALETTE.length]
  _stiChannelIdx++
  _stiChannelCache.set(channel, color)
  return color
}

/**
 * Marker shape for a STI note - take/give get distinct triangle orientations
 * (matches desktop _sti_marker_apex_flipped) so mutex direction never relies
 * on the red/green fill alone. Everything else keeps the default diamond.
 */
export function stiMarkerShape(note) {
  if (note === 'take_mutex') return 'take'
  if (note === 'give_mutex') return 'give'
  return 'diamond'
}

export { CORE_PALETTE, PALETTE, PALETTE_COLORBLIND, PALETTE_COLORBLIND_DARK }

// ---- Segment highlight colour helpers ------------------------------------

function _hexToHsv(cssHex) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(cssHex)
  if (!m) return null
  const r = parseInt(m[1], 16) / 255
  const g = parseInt(m[2], 16) / 255
  const b = parseInt(m[3], 16) / 255
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min
  let h = 0
  if (d !== 0) {
    if (max === r)      h = (g - b) / d % 6
    else if (max === g) h = (b - r) / d + 2
    else                h = (r - g) / d + 4
    h = h / 6; if (h < 0) h += 1
  }
  return { h, s: max === 0 ? 0 : d / max, v: max, d }
}

function _hsvToHex(h, s, v) {
  const i = Math.floor(h * 6), f = h * 6 - i
  const p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s)
  let r, g, b
  switch (i % 6) {
    case 0: r = v; g = t; b = p; break
    case 1: r = q; g = v; b = p; break
    case 2: r = p; g = v; b = t; break
    case 3: r = p; g = q; b = v; break
    case 4: r = t; g = p; b = v; break
    case 5: r = v; g = p; b = q; break
    default: r = 0; g = 0; b = 0
  }
  const x = n => Math.round(n * 255).toString(16).padStart(2, '0')
  return `#${x(r)}${x(g)}${x(b)}`
}

/**
 * Return a CSS hex colour lighter than cssHex by multiplying HSV value by factor.
 */
export function lighterColor(cssHex, factor = 1.6) {
  const hsv = _hexToHsv(cssHex)
  if (!hsv) return cssHex
  return _hsvToHex(hsv.h, hsv.s, Math.min(1, hsv.v * factor))
}

/**
 * Return the complementary (hue-opposite, boosted saturation/value) of cssHex.
 * Falls back to gold for achromatic colours.
 */
export function complementaryColor(cssHex) {
  const hsv = _hexToHsv(cssHex)
  if (!hsv || hsv.d < 0.01) return '#FFD700'
  return _hsvToHex(
    (hsv.h + 0.5) % 1,
    Math.max(hsv.s, 0.85),
    Math.max(hsv.v, 0.90),
  )
}
