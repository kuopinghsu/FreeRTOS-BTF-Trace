/**
 * Demo narration language: path candidates and picker helpers.
 *
 * Clips live at ``voice/<lang>/<file>`` with fallback to flat ``voice/<file>``
 * (the shipped English layout).
 */

export function normalizeVoiceLang(raw) {
  const s = String(raw || '').trim().replace(/_/g, '-').toLowerCase()
  if (!s) return ''
  const [a, b] = s.split('-')
  if (a === 'zh' && (b === 'tw' || b === 'hant' || b === 'hk' || b === 'mo')) return 'zh-tw'
  if (a === 'zh' && (b === 'cn' || b === 'sg' || b === 'hans')) return 'zh'
  return a || ''
}

export function pickVoiceLang(preferred, available, fallback = 'en') {
  const ids = (available || []).map(normalizeVoiceLang).filter(Boolean)
  const want = normalizeVoiceLang(preferred)
  if (want && ids.includes(want)) return want
  if (want) {
    const prefix = want.split('-')[0]
    const hit = ids.find(id => id === prefix || id.startsWith(`${prefix}-`))
    if (hit) return hit
  }
  const fb = normalizeVoiceLang(fallback) || 'en'
  if (ids.includes(fb)) return fb
  if (ids.includes('en')) return 'en'
  return ids[0] || fb
}

function normalizeRel(rel) {
  return String(rel || '')
    .replace(/\\/g, '/')
    .replace(/^\.\//, '')
    .replace(/\/{2,}/g, '/')
}

/**
 * Alternate relative paths for a ``voice/`` clip, preferred language first.
 * @param {string} rel
 * @param {string} lang
 * @param {string} [defaultLang]
 * @param {Map<string, string[]>} [folders]  real folder names of each language
 *   (voiceLangFolders), for packs that name them ``zh-CN`` or ``pt-BR``
 * @returns {string[]}
 */
export function voicePathCandidates(rel, lang, defaultLang = 'en', folders = new Map()) {
  const n = normalizeRel(rel)
  if (!n) return []
  const parts = n.split('/')
  // The last such folder: one above the demo may be called "voice" too.
  const voiceIdx = parts.slice(0, -1).map(p => p.toLowerCase()).lastIndexOf('voice')
  const out = []
  const add = (p) => {
    const s = normalizeRel(p)
    if (s && !out.includes(s)) out.push(s)
  }
  if (voiceIdx < 0) {
    add(n)
    return out
  }
  const prefix = parts.slice(0, voiceIdx + 1).join('/')
  const rest = parts.slice(voiceIdx + 1)
  let basename = rest.join('/')
  if (rest.length >= 2 && /^[a-z]{2}(?:-[a-z0-9]+)?$/i.test(rest[0])) {
    basename = rest.slice(1).join('/')
  }
  const langN = normalizeVoiceLang(lang)
  const defN = normalizeVoiceLang(defaultLang) || 'en'
  if (langN) {
    add(`${prefix}/${langN}/${basename}`)
    for (const name of folders.get(langN) || []) add(`${prefix}/${name}/${basename}`)
  }
  add(`${prefix}/${basename}`)
  if (defN && defN !== langN) {
    add(`${prefix}/${defN}/${basename}`)
    for (const name of folders.get(defN) || []) add(`${prefix}/${name}/${basename}`)
  }
  add(n)
  return out
}

/** In the order in which the desktop app tries them. */
const CLIP_EXTS = ['mp3', 'aac', 'wav', 'm4a', 'aiff', 'aif', 'ogg', 'flac']
const NESTED_CLIP_RE = new RegExp(`(?:^|/)voice/([^/]+)/[^/]+\\.(?:${CLIP_EXTS.join('|')})$`, 'i')
const FLAT_CLIP_RE = new RegExp(`(?:^|/)voice/[^/]+\\.(?:${CLIP_EXTS.join('|')})$`, 'i')

/** A path as in the script, then the same clip in the other formats. */
export function clipVariants(path) {
  const stem = String(path).replace(/\.[^./]+$/, '')
  return [path, ...CLIP_EXTS.map(ext => `${stem}.${ext}`).filter(p => p !== path)]
}

/** Folder names under ``voice/`` by normalized language: ``zh`` → ``['zh-CN']``. */
export function voiceLangFolders(files) {
  const names = new Set()
  for (const key of files instanceof Map ? files.keys() : Object.keys(files || {})) {
    const nested = normalizeRel(key).match(NESTED_CLIP_RE)
    if (nested) names.add(nested[1])
  }
  const out = new Map()
  for (const name of [...names].sort()) {
    const lang = normalizeVoiceLang(name)
    if (!out.has(lang)) out.set(lang, [])
    out.get(lang).push(name)
  }
  return out
}

export function discoverVoiceLangs(files) {
  const found = new Set()
  let flatDefault = false
  for (const key of files instanceof Map ? files.keys() : Object.keys(files || {})) {
    const n = normalizeRel(key)
    const nested = n.match(NESTED_CLIP_RE)
    if (nested) {
      found.add(normalizeVoiceLang(nested[1]))
      continue
    }
    if (FLAT_CLIP_RE.test(n)) flatDefault = true
  }
  if (flatDefault) found.add('en')
  return [...found].filter(Boolean)
}

export function mergeVoiceLangs(parsedLangs, discovered) {
  const base = parsedLangs?.list?.length
    ? parsedLangs.list.map(x => ({ ...x }))
    : [{ id: 'en', label: 'English' }]
  const labels = {
    en: 'English',
    zh: '简体中文',
    'zh-tw': '中文',
    ja: '日本語',
    ko: '한국어',
    de: 'Deutsch',
    fr: 'Français',
    es: 'Español',
  }
  for (const id of discovered || []) {
    const n = normalizeVoiceLang(id)
    if (n && !base.some(x => x.id === n)) base.push({ id: n, label: labels[n] || n })
  }
  const defaultId = parsedLangs?.defaultId || 'en'
  return { defaultId: base.some(x => x.id === defaultId) ? defaultId : base[0].id, list: base }
}
