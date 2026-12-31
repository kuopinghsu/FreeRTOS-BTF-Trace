import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { gzipSync, zipSync } from 'fflate'
import bz2 from 'bz2'

import {
  bzip2BlockCount,
  compressionFromName,
  decompressBtfBytes,
  decompressBtfEntries,
  isBtfOpenName,
  listZipBtfMembers,
  pickZipBtfMember,
  readResponseBytes,
  sniffCompression,
  zipMemberDisplayNames,
  zipNoBtfMessage,
} from '../src/utils/btfLoad.js'

const MINI = `#version 1.0.0
#timeScale us
100,Core_0,0,T,[0/1]A,0,resume
200,Core_0,0,T,[0/1]A,0,preempt
`

const MINI_B = `#version 1.0.0
#timeScale us
100,Core_0,0,T,[0/2]B,0,resume
150,Core_0,0,T,[0/2]B,0,preempt
`

// MINI compressed with bzip2 and encoded as base64.
const MINI_BZ2 = Buffer.from(
  'QlpoOTFBWSZTWWVIEOMAAAPfgAAQSAXwACgADAqqJ98AIABURTeqaNG1NAPRpM1BKp+qG1Aeo0aAaDTnt0oEBxBEVDoxkUjhVqRbK+IpFo6BgEnqq62GTCc6taFxcuDeTY5wMPY0H4u5IpwoSDKkCHGA',
  'base64',
)

// Three bzip2 streams: a trace header with one event, nothing, a second event.
const BZ2_STREAMS = [
  'QlpoOTFBWSZTWcxxHRYAAAHfgAAQSAV4ACgABAqCI5sAIAAjPRManpoaNTJ+qFBo0aDIDRkftGwpWlNes3zeMiY8PsQ+AAiqHAx+LuSKcKEhmOI6LA==',
  'QlpoORdyRThQkAAAAAA=',
  'QlpoOTFBWSZTWQlWoesAAAXfgAAQAARiACgABAqCAtQAIAAxQ00wADUA9T0IaThkSCHdXoyiRUcz30j4u5IpwoSASrUPWA==',
].map(text => Buffer.from(text, 'base64'))

describe('isBtfOpenName', () => {
  it('accepts plain and compressed names', () => {
    assert.equal(isBtfOpenName('a.btf'), true)
    assert.equal(isBtfOpenName('a.btf.gz'), true)
    assert.equal(isBtfOpenName('a.BZ2'), true)
    assert.equal(isBtfOpenName('pack.zip'), true)
    assert.equal(isBtfOpenName('a.csv'), false)
    assert.equal(isBtfOpenName('demo.xml'), false)
  })
})

describe('decompressBtfBytes', () => {
  it('passes through plain UTF-8', () => {
    const bytes = new TextEncoder().encode(MINI)
    assert.equal(sniffCompression(bytes), '')
    assert.match(decompressBtfBytes(bytes, 't.btf'), /resume/)
  })

  it('inflates gzip', () => {
    const gz = gzipSync(new TextEncoder().encode(MINI))
    assert.equal(sniffCompression(gz), 'gzip')
    assert.match(decompressBtfBytes(gz, 't.btf.gz'), /timeScale/)
  })

  it('refuses a damaged gzip or bzip2 file', () => {
    let text = MINI
    for (let i = 0; i < 9000; i += 1) text += `${200 + i * 7},Core_0,0,T,[0/${i % 9}]T${i % 9},0,resume,x${i * 31 % 977}\n`
    const [head, tail] = [text.slice(0, 1000), text.slice(1000)].map(s => gzipSync(new TextEncoder().encode(s)))
    const gz = new Uint8Array([...head, ...tail])
    assert.equal(decompressBtfBytes(gz, 'a.btf.gz'), text)
    assert.equal(decompressBtfBytes(new Uint8Array([...gz, 0, 0]), 'a.btf.gz'), text)
    // Most changed bits unpack without an error, to another text.
    for (let k = 0; k < 40; k += 1) {
      const bad = gz.slice()
      bad[20 + Math.floor(k * (gz.length - 60) / 40)] ^= 0x10
      assert.throws(() => decompressBtfBytes(bad, 'a.btf.gz'))
    }
    const wrongSum = gz.slice()
    wrongSum[head.length - 8] ^= 1
    assert.throws(() => decompressBtfBytes(wrongSum, 'a.btf.gz'), /GZIP data is corrupt/)

    const bz = new Uint8Array(MINI_BZ2)
    assert.match(decompressBtfBytes(bz, 'a.btf.bz2'), /timeScale/)
    bz[10] ^= 1 // the checksum of the block
    assert.throws(() => decompressBtfBytes(bz, 'a.btf.bz2'))
  })

  it('opens gzip and bzip2 files with zero padding', () => {
    const gz = text => gzipSync(new TextEncoder().encode(text))
    const read = (parts, name = 'a.btf.gz') => decompressBtfBytes(new Uint8Array(Buffer.concat(parts)), name)
    // Not compressible, so that the padding begins at any place of the input chunks.
    let long = MINI
    for (let i = 0, x = 1; i < 3000; i += 1) {
      x = (x * 48271) % 2147483647
      long += `${x},Core_0\n`
    }
    for (const n of [1, 3, 4, 512, 16 * 1024 - 1, 40_000]) {
      const pad = Buffer.alloc(n)
      assert.equal(read([gz(MINI), pad]), MINI)
      assert.equal(read([gz(long), pad]), long)
      assert.equal(read([gz(MINI), pad, gz(''), pad, gz(long), gz(MINI_B), pad]), MINI + long + MINI_B)
      assert.equal(read([MINI_BZ2, pad], 'a.btf.bz2'), MINI)
    }
    // Every place of the end of the stream near the end of an input chunk.
    const small = gz(MINI)
    for (let k = -12; k <= 12; k += 1) {
      const lead = gzipSync(new TextEncoder().encode(MINI), { filename: 'n'.repeat(16 * 1024 - small.length - 1 + k) })
      assert.equal(read([lead, Buffer.alloc(600)]), MINI)
    }
    const pad = Buffer.alloc(600)
    for (const junk of ['xx', 'more text', '\x1f\x8b']) {
      assert.throws(() => read([gz(MINI), pad, Buffer.from(junk, 'latin1')]), undefined, junk)
    }
    assert.throws(() => read([Buffer.from('some junk'), gz(MINI)]))
    assert.throws(() => read([pad, gz(MINI)]))
    const cut = gz(MINI).slice(0, -12)
    assert.throws(() => read([cut, pad]))
    assert.throws(() => decompressBtfEntries(
      new Uint8Array(Buffer.concat([gz(MINI), pad, gz(MINI)])), 'a.btf.gz', { maxExpanded: MINI.length + 5 }), /exceeds/)
  })

  it('caps gzip expansion before collecting an oversized result', () => {
    const gz = gzipSync(new Uint8Array(256 * 1024))
    assert.throws(
      () => decompressBtfEntries(gz, 'bomb.btf.gz', {
        maxExpanded: 64 * 1024,
        bombMinSize: Number.MAX_SAFE_INTEGER,
      }),
      /decompressed size exceeds/,
    )
  })

  it('inflates all streams of a bz2, as pbzip2 writes them', () => {
    const event1 = '#version 2.1.3\n0,Core_1,0,T,A[1],0,resume\n'
    const event2 = '5,Core_1,0,T,A[1],0,preempt\n'
    const [a, empty, b] = BZ2_STREAMS
    const inflate = parts => decompressBtfBytes(new Uint8Array(Buffer.concat(parts)), 't.btf.bz2')
    assert.equal(inflate([a, b]), event1 + event2)
    assert.equal(inflate([a, empty, b, b, empty]), event1 + event2 + event2)
    // The limit holds for all of them together.
    assert.throws(
      () => decompressBtfEntries(new Uint8Array(Buffer.concat([a, b])), 't.btf.bz2', { maxExpanded: 1_000_000 }),
      /exceeds/,
    )
  })

  it('inflates bz2', () => {
    const bytes = new Uint8Array(MINI_BZ2)
    assert.equal(sniffCompression(bytes), 'bz2')
    assert.equal(compressionFromName('t.btf.bz2'), 'bz2')
    assert.equal(typeof bz2.decompress, 'function')
    assert.equal(bzip2BlockCount(bytes), 1)
    assert.equal(decompressBtfBytes(bytes, 't.btf.bz2'), MINI)
  })

  it('uses bzip2 block bounds before decompression', () => {
    assert.throws(
      () => decompressBtfEntries(new Uint8Array(MINI_BZ2), 't.btf.bz2', { maxExpanded: 1024 }),
      /decompressed size exceeds/,
    )
  })

  it('extracts .btf from zip', () => {
    const zipped = zipSync({
      'readme.txt': new TextEncoder().encode('nope'),
      'traces/demo.btf': new TextEncoder().encode(MINI),
    })
    assert.equal(sniffCompression(zipped), 'zip')
    assert.equal(pickZipBtfMember({
      'readme.txt': new Uint8Array(),
      'traces/demo.btf': new Uint8Array(),
    }), 'traces/demo.btf')
    assert.match(decompressBtfBytes(zipped, 'pack.zip'), /preempt/)
  })

  it('errors when zip has no .btf', () => {
    const zipped = zipSync({
      'readme.txt': new TextEncoder().encode('nope'),
    })
    assert.throws(
      () => decompressBtfEntries(zipped, 'empty.zip'),
      /no \.btf member/,
    )
    assert.match(zipNoBtfMessage(['readme.txt']), /no \.btf member/)
  })

  it('opens all .btf members from a multi-file zip', () => {
    const zipped = zipSync({
      'a.btf': new TextEncoder().encode(MINI),
      'nested/b.btf': new TextEncoder().encode(MINI_B),
      'readme.txt': new TextEncoder().encode('x'),
    })
    assert.deepEqual(
      listZipBtfMembers(['readme.txt', 'a.btf', 'nested/b.btf']),
      ['a.btf', 'nested/b.btf'],
    )
    const entries = decompressBtfEntries(zipped, 'pack.zip')
    assert.equal(entries.length, 2)
    assert.deepEqual(entries.map(e => e.name), ['pack.zip::a.btf', 'pack.zip::b.btf'])
    assert.match(entries[0].text, /\[0\/1\]A/)
    assert.match(entries[1].text, /\[0\/2\]B/)
  })

  it('leaves out the ._ files of the macOS Finder', () => {
    assert.equal(pickZipBtfMember(['__MACOSX/._run.btf', 'zz/', 'zz/run.btf']), 'zz/run.btf')
    assert.deepEqual(
      listZipBtfMembers(['a.btf', '__MACOSX/._a.btf', 'd/._b.btf', 'd/b.btf']),
      ['a.btf', 'd/b.btf'],
    )
    assert.throws(() => pickZipBtfMember(['notes.txt', '__MACOSX/._a.btf']), /found: notes\.txt\)/)
    const entries = decompressBtfEntries(zipSync({
      'run1.btf': new TextEncoder().encode(MINI),
      '__MACOSX/._run1.btf': new Uint8Array([0, 5, 0x16, 7]),
    }), 'finder.zip')
    // The label under which older versions saved the marks.
    assert.deepEqual(entries, [{ name: 'finder.zip::run1.btf', text: MINI }])
  })

  it('disambiguates colliding basenames', () => {
    assert.deepEqual(
      zipMemberDisplayNames(['x/a.btf', 'y/a.btf']),
      ['x/a.btf', 'y/a.btf'],
    )
    assert.deepEqual(
      zipMemberDisplayNames(['x/a.btf', 'y/a.btf'], 'pack.zip'),
      ['pack.zip::x/a.btf', 'pack.zip::y/a.btf'],
    )
  })

  it('caps ZIP members and aggregate expansion', () => {
    const zipped = zipSync({
      'a.btf': new TextEncoder().encode(MINI),
      'b.btf': new TextEncoder().encode(MINI_B),
    })
    assert.throws(
      () => decompressBtfEntries(zipped, 'pack.zip', { maxEntries: 1 }),
      /too many entries/,
    )
    assert.throws(
      () => decompressBtfEntries(zipped, 'pack.zip', { maxExpanded: 10 }),
      /decompressed size exceeds/,
    )
  })

  it('rejects oversized raw input before decoding', () => {
    assert.throws(
      () => decompressBtfEntries(new Uint8Array(11), 'large.btf', { maxInput: 10 }),
      /Trace input exceeds/,
    )
  })
})

describe('readResponseBytes', () => {
  it('uses Content-Length for an early rejection', async () => {
    const response = new Response(new Uint8Array([1]), {
      headers: { 'content-length': '11' },
    })
    await assert.rejects(readResponseBytes(response, 10), /Trace response exceeds/)
  })

  it('caps a chunked response while streaming', async () => {
    const response = new Response(new ReadableStream({
      start(controller) {
        controller.enqueue(new Uint8Array(6))
        controller.enqueue(new Uint8Array(6))
        controller.close()
      },
    }))
    await assert.rejects(readResponseBytes(response, 10), /Trace response exceeds/)
  })
})
