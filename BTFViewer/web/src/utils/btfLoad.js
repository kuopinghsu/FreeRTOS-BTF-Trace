/**
 * Load BTF text from a plain .btf file or a gz / bz2 / zip container.
 */

import { FlateErrorCode, Gunzip } from 'fflate'
import bz2 from 'bz2'
import { crc32Bytes } from './colors.js'
import { readZipContainer } from './zipContainer.js'

export const BTF_MAX_INPUT_BYTES = 256 * 1024 * 1024
export const BTF_MAX_EXPANDED_BYTES = 256 * 1024 * 1024
export const BTF_MAX_ARCHIVE_ENTRIES = 256
export const BTF_MAX_COMPRESSION_RATIO = 250
export const BTF_BOMB_MIN_SIZE = 64 * 1024

const GZIP_INPUT_CHUNK_BYTES = 16 * 1024
const GZIP_MIN_STREAM_BYTES = 18 // header, checksum and length
const BZ2_BLOCK_MAGIC = [0x31, 0x41, 0x59, 0x26, 0x53, 0x59]
const BZ2_END_MAGIC = [0x17, 0x72, 0x45, 0x38, 0x50, 0x90]

const BTF_NAME_RE = /\.btf(\.(gz|bz2|zip))?$/i
const ARCHIVE_RE = /\.(gz|bz2|zip)$/i

/** @param {string} name */
export function isBtfOpenName(name) {
  const lower = String(name || '').toLowerCase()
  return lower.endsWith('.btf')
    || lower.endsWith('.btf.gz')
    || lower.endsWith('.btf.bz2')
    || lower.endsWith('.btf.zip')
    || lower.endsWith('.gz')
    || lower.endsWith('.bz2')
    || lower.endsWith('.zip')
}

/** File picker `accept` attribute value. */
export const BTF_FILE_ACCEPT = '.btf,.btf.gz,.gz,.btf.bz2,.bz2,.btf.zip,.zip'

/** showOpenFilePicker accept map. */
export const BTF_FILE_PICKER_ACCEPT = {
  'application/octet-stream': [
    '.btf', '.btf.gz', '.gz', '.btf.bz2', '.bz2', '.btf.zip', '.zip',
  ],
  'text/plain': ['.btf'],
  'application/gzip': ['.gz', '.btf.gz'],
  'application/x-bzip2': ['.bz2', '.btf.bz2'],
  'application/zip': ['.zip', '.btf.zip'],
}

/**
 * @param {Uint8Array} bytes
 * @returns {'gzip'|'bz2'|'zip'|''}
 */
export function sniffCompression(bytes) {
  if (!bytes || bytes.length < 3) return ''
  if (bytes[0] === 0x1f && bytes[1] === 0x8b) return 'gzip'
  if (bytes[0] === 0x42 && bytes[1] === 0x5a && bytes[2] === 0x68) return 'bz2'
  if (bytes[0] === 0x50 && bytes[1] === 0x4b) return 'zip'
  return ''
}

/**
 * @param {string} name
 * @returns {'gzip'|'bz2'|'zip'|''}
 */
export function compressionFromName(name) {
  const lower = String(name || '').toLowerCase()
  if (lower.endsWith('.gz') || lower.endsWith('.btf.gz')) return 'gzip'
  if (lower.endsWith('.bz2') || lower.endsWith('.btf.bz2')) return 'bz2'
  if (lower.endsWith('.zip') || lower.endsWith('.btf.zip')) return 'zip'
  return ''
}

/** @param {string} member */
function zipMemberBaseName(member) {
  const parts = String(member || '').replace(/\\/g, '/').split('/')
  return parts[parts.length - 1] || member
}

/**
 * Unique tab labels for zip members (bare basename, or full path on collision).
 * Multi-member archives prefix ``archive.zip::`` so two zips with the same
 * ``foo.btf`` stay distinct (desktop ``zip::member`` parity).
 * @param {string[]} members
 * @param {string} [archiveName]
 * @param {boolean} [prefixed] prefix a single member as well
 * @returns {string[]}
 */
export function zipMemberDisplayNames(members, archiveName = '', prefixed = members.length > 1) {
  const archive = zipMemberBaseName(archiveName)
  const bases = members.map(zipMemberBaseName)
  const counts = new Map()
  for (const b of bases) counts.set(b, (counts.get(b) || 0) + 1)
  return members.map((m, i) => {
    const base = bases[i]
    const inner = (counts.get(base) || 0) > 1 ? String(m).replace(/\\/g, '/') : base
    if (archive && prefixed) return `${archive}::${inner}`
    return inner
  })
}

/** True for the metadata files macOS adds to a zip (``__MACOSX/._run.btf``). */
function isZipCompanion(name) {
  const parts = name.replace(/\\/g, '/').split('/')
  return parts.includes('__MACOSX') || parts[parts.length - 1].startsWith('._')
}

/** Entry names without directories and macOS metadata. */
function zipFileEntries(names) {
  return (names || []).filter(n => n && !n.endsWith('/') && !n.endsWith('\\') && !isZipCompanion(n))
}

/**
 * @param {string[]} names
 * @returns {string[]}
 */
export function listZipBtfMembers(names) {
  const files = zipFileEntries(names)
  const btf = files.filter(n => {
    const l = n.toLowerCase()
    return l.endsWith('.btf') && !l.endsWith('.btf.gz') && !l.endsWith('.btf.bz2')
  })
  return btf.slice().sort((a, b) => {
    const da = (a.match(/[/\\]/g) || []).length
    const db = (b.match(/[/\\]/g) || []).length
    if (da !== db) return da - db
    // Code-point order, as desktop sorted(key=str.lower).
    const x = a.toLowerCase()
    const y = b.toLowerCase()
    return x < y ? -1 : (x > y ? 1 : 0)
  })
}

/**
 * @param {string[]} names
 * @returns {string}
 */
export function zipNoBtfMessage(names) {
  const files = zipFileEntries(names)
  if (!files.length) return 'ZIP archive contains no files'
  const sample = files.slice().sort().slice(0, 8).join(', ')
  const more = files.length > 8 ? '…' : ''
  return `ZIP archive has no .btf member (found: ${sample}${more})`
}

/**
 * @param {Record<string, Uint8Array>|string[]} filesOrNames
 * @returns {string}
 */
export function pickZipBtfMember(filesOrNames) {
  const names = Array.isArray(filesOrNames)
    ? filesOrNames
    : Object.keys(filesOrNames || {})
  const btf = listZipBtfMembers(names)
  if (btf.length === 1) return btf[0]
  if (btf.length > 1) {
    const top = btf.filter(n => !n.includes('/') && !n.includes('\\'))
    return (top.length ? top : btf).slice().sort()[0]
  }
  throw new Error(zipNoBtfMessage(names))
}

function utf8Decode(bytes) {
  return new TextDecoder('utf-8', { fatal: false }).decode(bytes)
}

function assertByteLimit(size, limit, description) {
  if (!Number.isSafeInteger(size) || size < 0 || size > limit) {
    throw new Error(`${description} exceeds the ${Math.floor(limit / (1024 * 1024))} MB limit`)
  }
}

function assertCompressionRatio(inputSize, outputSize, maxRatio, bombMinSize, description) {
  if (outputSize > bombMinSize && inputSize > 0 && outputSize / inputSize > maxRatio) {
    throw new Error(`${description} looks like a compression bomb`)
  }
}

function concatChunks(chunks, total) {
  const output = new Uint8Array(total)
  let offset = 0
  for (const chunk of chunks) {
    output.set(chunk, offset)
    offset += chunk.length
  }
  return output
}

function gunzipBounded(bytes, { maxExpanded, maxRatio, bombMinSize }) {
  const chunks = []
  let total = 0
  // A file may hold several streams, each with its own checksum at its end.
  const members = []
  let from = 0
  while (from >= 0) {
    const first = from
    const known = members.length
    let end = first
    from = -1
    const stream = new Gunzip((chunk) => {
      total += chunk.length
      assertByteLimit(total, maxExpanded, 'GZIP decompressed size')
      chunks.push(chunk)
    })
    stream.onmember = (offset) => members.push({ inputEnd: first + offset, outputEnd: total })
    try {
      while (end < bytes.length) {
        const offset = end
        end = Math.min(bytes.length, offset + GZIP_INPUT_CHUNK_BYTES)
        stream.push(bytes.subarray(offset, end), end === bytes.length)
      }
      members.push({ inputEnd: bytes.length, outputEnd: total, last: true })
    } catch (error) {
      if (error?.code !== FlateErrorCode.InvalidHeader) throw error
      // No header follows: fflate takes zero padding for another stream.
      const before = members[members.length - 1]
      const inputStart = members.length > known ? before.inputEnd : first
      const output = concatChunks(chunks, total).subarray(before?.outputEnd ?? 0)
      const inputEnd = paddedGzipEnd(bytes, inputStart, end, output)
      if (inputEnd < 0) throw error
      members.push({ inputEnd, outputEnd: total })
      from = inputEnd
      while (from < bytes.length && bytes[from] === 0) from += 1
      if (from === bytes.length) from = -1
      // Too short for a stream, and fflate says nothing about it.
      else if (bytes.length - from < GZIP_MIN_STREAM_BYTES) throw error
    }
  }
  assertCompressionRatio(bytes.length, total, maxRatio, bombMinSize, 'GZIP data')
  const output = concatChunks(chunks, total)
  assertGzipChecksums(bytes, output, members)
  return output
}

/**
 * Where the gzip stream from byte *start* that unpacked to *output* ends, if a
 * zero follows it; else -1. Its last 8 bytes are the checksum and the length.
 */
function paddedGzipEnd(bytes, start, end, output) {
  if (bytes[start] !== 0x1f || bytes[start + 1] !== 0x8b) return -1
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const crc = crc32Bytes(output)
  for (let at = end - 9; at >= start + 10; at -= 1) {
    if (bytes[at + 8] === 0 && view.getUint32(at, true) === crc
      && view.getUint32(at + 4, true) === output.length) return at + 8
  }
  return -1
}

/** fflate does not check them, and damaged data often unpacks without an error. */
function assertGzipChecksums(bytes, output, members) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  let start = 0
  for (const { inputEnd, outputEnd, last } of members) {
    const crc = crc32Bytes(output.subarray(start, outputEnd))
    start = outputEnd
    let at = inputEnd - 8
    // fflate accepts up to three bytes of padding after the last stream.
    const lowest = last ? at - 3 : at
    while (at >= lowest && at >= 0 && view.getUint32(at, true) !== crc) at -= 1
    if (at < lowest || at < 0) throw new Error('GZIP data is corrupt')
  }
}

function matchesBz2Magic(magic, bytes, byteIndex, shift) {
  for (let i = 0; i < magic.length; i += 1) {
    const pair = (bytes[byteIndex + i] << 8) | (bytes[byteIndex + i + 1] || 0)
    if (((pair >>> (8 - shift)) & 0xff) !== magic[i]) return false
  }
  return true
}

/** Count bit-aligned bzip2 block headers without expanding the stream. */
export function bzip2BlockCount(bytes) {
  let count = 0
  for (let shift = 0; shift < 8; shift += 1) {
    for (let i = 4; i + BZ2_BLOCK_MAGIC.length < bytes.length; i += 1) {
      if (matchesBz2Magic(BZ2_BLOCK_MAGIC, bytes, i, shift)) count += 1
    }
  }
  return count
}

/**
 * True when one bzip2 stream ends and the next one begins at byte *at*:
 * end magic, 32-bit CRC and padding before it, 'BZh1'..'BZh9' and a magic after it.
 */
function isBz2StreamStart(bytes, at) {
  if (bytes[at] !== 0x42 || bytes[at + 1] !== 0x5a || bytes[at + 2] !== 0x68) return false
  if (!(bytes[at + 3] >= 0x31 && bytes[at + 3] <= 0x39)) return false
  if (!matchesBz2Magic(BZ2_BLOCK_MAGIC, bytes, at + 4, 0)
    && !matchesBz2Magic(BZ2_END_MAGIC, bytes, at + 4, 0)) return false
  if (matchesBz2Magic(BZ2_END_MAGIC, bytes, at - 10, 0)) return true
  for (let shift = 1; shift < 8; shift += 1) {
    if (matchesBz2Magic(BZ2_END_MAGIC, bytes, at - 11, shift)) return true
  }
  return false
}

/** The streams of a .bz2: pbzip2 and lbzip2 write one per block, bz2.decompress reads one. */
function splitBz2Streams(bytes) {
  const streams = []
  let start = 0
  for (let at = bytes.indexOf(0x42, 4); at >= 0; at = bytes.indexOf(0x42, at + 1)) {
    if (!isBz2StreamStart(bytes, at)) continue
    streams.push(bytes.subarray(start, at))
    start = at
  }
  streams.push(bytes.subarray(start))
  return streams
}

function bunzipBounded(bytes, { maxExpanded, maxRatio, bombMinSize }) {
  const streams = splitBz2Streams(bytes)
  let maxTotal = 0
  for (const stream of streams) {
    const blockSizeDigit = stream[3]
    if (blockSizeDigit < 0x31 || blockSizeDigit > 0x39) {
      throw new Error('Invalid bzip2 block size')
    }
    maxTotal += bzip2BlockCount(stream) * (blockSizeDigit - 0x30) * 100_000
  }
  assertByteLimit(maxTotal, maxExpanded, 'Bzip2 decompressed size')
  const chunks = []
  let total = 0
  for (const stream of streams) {
    const chunk = bz2.decompress(stream, true)
    total += chunk.length
    assertByteLimit(total, maxExpanded, 'Bzip2 decompressed size')
    chunks.push(chunk)
  }
  assertCompressionRatio(bytes.length, total, maxRatio, bombMinSize, 'Bzip2 data')
  return chunks.length === 1 ? chunks[0] : concatChunks(chunks, total)
}

/** Read a fetch response without ever buffering more than the configured cap. */
export async function readResponseBytes(response, maxBytes = BTF_MAX_INPUT_BYTES) {
  const rawLength = response?.headers?.get?.('content-length')
  let contentLength = null
  if (rawLength != null && rawLength !== '') {
    contentLength = Number(rawLength)
    assertByteLimit(contentLength, maxBytes, 'Trace response')
  }
  if (!response?.body?.getReader) {
    const bytes = new Uint8Array(await response.arrayBuffer())
    assertByteLimit(bytes.length, maxBytes, 'Trace response')
    return bytes
  }
  const reader = response.body.getReader()
  const output = contentLength == null ? null : new Uint8Array(contentLength)
  const chunks = []
  let total = 0
  try {
    while (true) {
      const { done, value } = await reader.read()
      if (done) break
      const chunkLength = value?.byteLength || 0
      const offset = total
      total += chunkLength
      assertByteLimit(total, maxBytes, 'Trace response')
      if (output && total > output.length) throw new Error('Trace response exceeds Content-Length')
      if (chunkLength) {
        if (output) output.set(value, offset)
        else chunks.push(value)
      }
    }
  } catch (error) {
    await reader.cancel(error).catch(() => {})
    throw error
  }
  if (output) {
    if (total !== output.length) throw new Error('Trace response ended before Content-Length')
    return output
  }
  return concatChunks(chunks, total)
}

/**
 * @typedef {{ name: string, text: string }} BtfEntry
 */

/**
 * Decompress bytes into one or more BTF text entries (multi-BTF zip → many).
 * @param {Uint8Array} bytes
 * @param {string} [name]
 * @returns {BtfEntry[]}
 */
export function decompressBtfEntries(bytes, name = '', {
  maxInput = BTF_MAX_INPUT_BYTES,
  maxExpanded = BTF_MAX_EXPANDED_BYTES,
  maxEntries = BTF_MAX_ARCHIVE_ENTRIES,
  maxRatio = BTF_MAX_COMPRESSION_RATIO,
  bombMinSize = BTF_BOMB_MIN_SIZE,
} = {}) {
  assertByteLimit(bytes?.length, maxInput, 'Trace input')
  const kind = sniffCompression(bytes) || compressionFromName(name)
  if (!kind) {
    return [{ name: name || 'trace.btf', text: utf8Decode(bytes) }]
  }

  if (kind === 'gzip') {
    const outName = (name && name.replace(/\.gz$/i, '')) || 'trace.btf'
    const output = gunzipBounded(bytes, { maxExpanded, maxRatio, bombMinSize })
    return [{ name: outName.endsWith('.btf') ? outName : `${outName}.btf`, text: utf8Decode(output) }]
  }
  if (kind === 'bz2') {
    const outName = (name && name.replace(/\.bz2$/i, '')) || 'trace.btf'
    const output = bunzipBounded(bytes, { maxExpanded, maxRatio, bombMinSize })
    return [{ name: outName.endsWith('.btf') ? outName : `${outName}.btf`, text: utf8Decode(output) }]
  }
  if (kind === 'zip') {
    const { members: files } = readZipContainer(bytes, {
      containerDesc: 'BTF ZIP',
      maxEntries,
      maxUncompressed: maxExpanded,
      maxRatio,
      bombMinSize,
    })
    const names = Object.keys(files)
    const members = listZipBtfMembers(names)
    if (!members.length) throw new Error(zipNoBtfMessage(names))
    // A trace next to a macOS companion keeps the longer label: older versions
    // took the companion for a second trace and saved the marks under that name.
    const labels = zipMemberDisplayNames(members, name,
      members.length > 1 || names.some(n => isZipCompanion(n) && n.toLowerCase().endsWith('.btf')))
    return members.map((member, i) => ({
      name: labels[i],
      text: utf8Decode(files[member]),
    }))
  }
  return [{ name: name || 'trace.btf', text: utf8Decode(bytes) }]
}

/**
 * @param {Uint8Array} bytes
 * @param {string} [name]
 * @returns {string} UTF-8 BTF text (first entry; multi-zip callers should use decompressBtfEntries)
 */
export function decompressBtfBytes(bytes, name = '') {
  const entries = decompressBtfEntries(bytes, name)
  return entries[0].text
}

/**
 * @param {File|Blob} file
 * @param {string} [name]
 * @returns {Promise<BtfEntry[]>}
 */
export async function loadBtfEntriesFromFile(file, name) {
  const label = name || (file && 'name' in file ? file.name : '') || ''
  if (Number.isFinite(file?.size)) assertByteLimit(file.size, BTF_MAX_INPUT_BYTES, 'Trace input')
  const buf = await file.arrayBuffer()
  return decompressBtfEntries(new Uint8Array(buf), label)
}

/**
 * @param {File|Blob} file
 * @param {string} [name]
 * @returns {Promise<string>}
 */
export async function loadBtfTextFromFile(file, name) {
  const entries = await loadBtfEntriesFromFile(file, name)
  return entries[0].text
}

/** @deprecated kept for callers that only need the extension check */
export function looksLikeBtfName(name) {
  return BTF_NAME_RE.test(name) || ARCHIVE_RE.test(name)
}
