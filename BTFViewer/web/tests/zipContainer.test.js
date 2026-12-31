import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { zipSync, strToU8 } from 'fflate'

import {
  CONTAINER_MAX_ENTRIES,
  isSafeMember,
  readZipContainer,
} from '../src/utils/zipContainer.js'

function zip(entries) {
  const files = {}
  for (const [name, data] of entries) {
    files[name] = typeof data === 'string' ? strToU8(data) : data
  }
  return zipSync(files, { level: 0 })
}

describe('isSafeMember', () => {
  it('accepts plain relative paths', () => {
    for (const n of ['a.txt', 'a/b.txt', 'trace/source.btf', 'voice/en/01.mp3', 'a/b/']) {
      assert.equal(isSafeMember(n), true, n)
    }
  })
  it('rejects traversal and roots', () => {
    for (const n of ['../x', 'a/../b', '/x', '~/x', 'C:\\x', 'a\\b', ' s', '', 'a/./b', 'a\0b']) {
      assert.equal(isSafeMember(n), false, n)
    }
  })
})

describe('readZipContainer', () => {
  it('returns only safe members, with warnings for the rest', () => {
    const out = readZipContainer(zip([
      ['ok/a.txt', 'a'],
      ['../evil', 'x'],
      ['/abs', 'x'],
    ]))
    assert.deepEqual(Object.keys(out.members).sort(), ['ok/a.txt'])
    assert.equal(out.warnings.length, 2)
  })

  it('rejects a non-zip input', () => {
    assert.throws(
      () => readZipContainer(new TextEncoder().encode('not a zip'), { containerDesc: '.btfw / ZIP' }),
      /not a .btfw \/ ZIP container/,
    )
  })

  it('rejects too many entries', () => {
    const entries = []
    for (let i = 0; i < CONTAINER_MAX_ENTRIES + 2; i += 1) entries.push([`f${i}.txt`, 'x'])
    assert.throws(() => readZipContainer(zip(entries)), /too many entries/)
  })

  it('rejects a compression bomb', () => {
    const bomb = zipSync({ 'big.bin': new Uint8Array(4 * 1024 * 1024) }, { level: 6 })
    assert.throws(() => readZipContainer(bomb), /compression bomb/)
  })

  it('caps total decompressed size', () => {
    const z = zipSync({ 'a.bin': new Uint8Array(2048) }, { level: 6 })
    assert.throws(() => readZipContainer(z, { maxUncompressed: 100 }), /decompressed size/)
  })

  it('refuses damaged data', () => {
    let text = ''
    for (let i = 0; i < 5000; i += 1) text += `${i * 7},Core_0,0,T,[0/${i % 9}]T${i % 9},0,resume,x${i * 31 % 977}\n`
    const good = zipSync({ 'dir/': new Uint8Array(0), 'a.btf': strToU8(text), 'b.txt': strToU8('b') }, { level: 6 })
    assert.deepEqual(Object.keys(readZipContainer(good).members), ['a.btf', 'b.txt'])
    // Also when it does not start at the beginning of its buffer.
    const shifted = new Uint8Array(good.length + 3)
    shifted.set(good, 3)
    assert.equal(readZipContainer(shifted.subarray(3)).members['b.txt'][0], 0x62)
    // Most changed bits unpack without an error, to another text.
    for (let k = 0; k < 40; k += 1) {
      const bad = good.slice()
      bad[200 + Math.floor(k * (good.length - 600) / 40)] ^= 0x10
      assert.throws(() => readZipContainer(bad), /^Error: archive (entry "a\.btf" is corrupt|is corrupt or cannot be read: )/)
    }
    assert.throws(() => readZipContainer(good.slice(0, 5000)), /archive is corrupt or cannot be read/)
  })
})
