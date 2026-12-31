/**
 * Hardened ZIP-container reader — one safe path for every archive BTFViewer opens.
 * Keep in sync with btf_viewer_pkg/zip_container.py.
 *
 * The semantic layer on top is the .btfw package reader (workspace.js), which
 * covers both portable workspaces and shareable demo tours.
 *
 * Guarantees for any archive read through here:
 *  - member names are plain relative POSIX paths — no `..`, no absolute / drive /
 *    UNC roots, no backslashes or NUL (unsafe names are skipped with a warning);
 *  - the entry count is capped (CONTAINER_MAX_ENTRIES);
 *  - the total decompressed size is capped (CONTAINER_MAX_UNCOMPRESSED_BYTES);
 *  - entries whose decompressed / stored ratio is implausible are refused as
 *    compression bombs;
 *  - an entry that does not match its checksum is refused as corrupt;
 *  - nothing in the archive is executed and nothing is fetched.
 */
import { unzipSync } from 'fflate'
import { crc32Bytes } from './colors.js'

export const CONTAINER_MAX_ENTRIES = 4096
export const CONTAINER_MAX_UNCOMPRESSED_BYTES = 512 * 1024 * 1024
export const CONTAINER_MAX_COMPRESSION_RATIO = 250
export const CONTAINER_BOMB_MIN_SIZE = 64 * 1024

/** A plain relative POSIX path with no traversal / root. */
export function isSafeMember(name) {
  const n = String(name ?? '')
  if (!n || n !== n.trim()) return false
  if (n.includes('\\') || n.includes('\0')) return false
  if (n.startsWith('/') || n.startsWith('~')) return false
  // Windows drive / UNC (`C:\...`).
  if (n.length >= 2 && n[1] === ':') return false
  const parts = n.split('/')
  for (let i = 0; i < parts.length; i += 1) {
    const p = parts[i]
    if (p === '.' || p === '..') return false
    if (p === '' && i !== parts.length - 1) return false
  }
  return true
}

/**
 * A function that returns the CRC-32 of the next entry in the archive's
 * directory. fflate neither checks it nor hands it out, and damaged data often
 * unpacks to something else without an error.
 */
function directoryChecksums(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  // The end record is found as in fflate, so that both read the same directory.
  let end = bytes.length - 22
  while (end > 0 && view.getUint32(end, true) !== 0x06054b50) end -= 1
  let at = view.getUint32(end + 16, true)
  if (end >= 20 && view.getUint32(end - 20, true) === 0x07064b50) {
    const end64 = view.getUint32(end - 12, true)
    if (view.getUint32(end64, true) === 0x06064b50) at = view.getUint32(end64 + 48, true)
  }
  return () => {
    const crc = view.getUint32(at + 16, true)
    at += 46 + view.getUint16(at + 28, true) + view.getUint16(at + 30, true) + view.getUint16(at + 32, true)
    return crc
  }
}

/**
 * Read `bytes` as a hardened ZIP container.
 * @returns {{ members: Record<string, Uint8Array>, warnings: string[] }}
 *   only the safe-named, non-directory members.
 */
export function readZipContainer(bytes, {
  containerDesc = 'ZIP',
  maxEntries = CONTAINER_MAX_ENTRIES,
  maxUncompressed = CONTAINER_MAX_UNCOMPRESSED_BYTES,
  maxRatio = CONTAINER_MAX_COMPRESSION_RATIO,
  bombMinSize = CONTAINER_BOMB_MIN_SIZE,
} = {}) {
  if (!(bytes instanceof Uint8Array) || bytes.length < 4
      || bytes[0] !== 0x50 || bytes[1] !== 0x4b) {
    throw new Error(`not a ${containerDesc} container`)
  }
  let count = 0
  let total = 0
  const warnings = []
  const checksums = new Map()
  let refused = null
  const refuse = (message) => {
    refused = new Error(message)
    throw refused
  }
  let raw
  try {
    const nextChecksum = directoryChecksums(bytes)
    raw = unzipSync(bytes, {
      filter: (f) => {
        count += 1
        if (count > maxEntries) refuse(`archive has too many entries (> ${maxEntries})`)
        const checksum = nextChecksum()
        if (f.name.endsWith('/')) return false
        if (!isSafeMember(f.name)) {
          warnings.push(`skipped unsafe member name: ${JSON.stringify(f.name)}`)
          return false
        }
        if (f.originalSize > bombMinSize && f.size > 0
            && f.originalSize / f.size > maxRatio) {
          refuse(`archive entry ${JSON.stringify(f.name)} looks like a compression bomb`)
        }
        total += f.originalSize
        if (total > maxUncompressed) refuse('archive decompressed size exceeds the limit')
        checksums.set(f.name, checksum)
        return true
      },
    })
  } catch (err) {
    if (err === refused) throw err
    throw new Error(`archive is corrupt or cannot be read: ${err?.message || err}`, { cause: err })
  }
  for (const [name, checksum] of checksums) {
    if (crc32Bytes(raw[name]) !== checksum) {
      throw new Error(`archive entry ${JSON.stringify(name)} is corrupt`)
    }
  }
  return { members: raw, warnings }
}
