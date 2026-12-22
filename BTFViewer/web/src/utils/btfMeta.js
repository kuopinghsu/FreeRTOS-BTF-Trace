/** BTF header metadata helpers (shared semantics with desktop parser). */

export const META_KEY_RE = /^[\w.-]+$/
export const SUPPORTED_BTF_VERSION_MAJOR = 2

/** @returns {string|null} warning message, or null if ok / absent */
export function checkBtfVersion(meta) {
  const v = meta?.version
  if (!v) return null
  // Strict integer major, as desktop int(): '2abc' / 'v2' are unrecognized.
  const head = String(v).split('.')[0].trim()
  if (!/^[+-]?\d+$/.test(head)) return `Unrecognized BTF version: ${v}`
  const major = Number.parseInt(head, 10)
  if (major !== SUPPORTED_BTF_VERSION_MAJOR) {
    return `Unsupported BTF format version: ${v} (expected 2.x)`
  }
  return null
}

export function applyBtfVersionWarning(meta) {
  if (!meta || typeof meta !== 'object') return
  const warn = checkBtfVersion(meta)
  if (warn) meta._versionWarning = warn
}
