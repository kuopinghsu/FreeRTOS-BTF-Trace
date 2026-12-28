/** What tells one trace from another: files of the same name can differ. */

const BLOCK = 64
const MAX_BLOCKS = 16_384

/** 53-bit hash (cyrb53) of the text, of evenly spaced parts if it is long. */
function hashText(text) {
  const step = Math.max(BLOCK, Math.floor(text.length / MAX_BLOCKS))
  let h1 = 0xdeadbeef
  let h2 = 0x41c6ce57
  for (let at = 0; at < text.length; at += step) {
    const end = Math.min(at + BLOCK, text.length)
    for (let i = at; i < end; i++) {
      const c = text.charCodeAt(i)
      h1 = Math.imul(h1 ^ c, 2654435761)
      h2 = Math.imul(h2 ^ c, 1597334677)
    }
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909)
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909)
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36)
}

/** The key of a trace in the tabs, the saved session and the trace cache. */
export function traceKey(name, text) {
  return `${name}|${text.length}-${hashText(text)}`
}
