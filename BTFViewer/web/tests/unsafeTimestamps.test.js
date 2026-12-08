import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { isUnsafeBtfInt, tryParseBtfInt } from '../src/utils/colors.js'

const HEADER = '#version 2.2.0\n#timeScale ns\n'

function line(t, src, ev, tgt) {
  return `${t},${src},0,T,${tgt},0,${ev}`
}

describe('isUnsafeBtfInt', () => {
  it('flags decimal and hex beyond 2^53 only', () => {
    assert.equal(isUnsafeBtfInt('9007199254740991'), false)
    assert.equal(isUnsafeBtfInt('9007199254740992'), true)
    assert.equal(isUnsafeBtfInt('1700000000000000000'), true)
    assert.equal(isUnsafeBtfInt('-9007199254740992'), true)
    assert.equal(isUnsafeBtfInt('0x1FFFFFFFFFFFFF'), false)
    assert.equal(isUnsafeBtfInt('0x20000000000000'), true)
    assert.equal(isUnsafeBtfInt('-0x20000000000000'), true)
    assert.equal(isUnsafeBtfInt(' 42 '), false)
    assert.equal(isUnsafeBtfInt('abc'), false)
    assert.equal(isUnsafeBtfInt(''), false)
  })

  it('leaves tryParseBtfInt unchanged for other callers (e.g. 64-bit pointers)', () => {
    assert.equal(tryParseBtfInt('0x10'), 16)
    assert.equal(tryParseBtfInt('1700000000000000000'), null)
    assert.equal(typeof tryParseBtfInt('0xffff800012345678'), 'number')
  })
})

describe('parseBtf with timestamps beyond 2^53', () => {
  it('skips them and reports a timestamp warning instead of rounding', async () => {
    const big = 1700000000000000000n
    const text = HEADER + [
      line(String(big), 'Core_0', 'resume', '[0/0]TaskA'),
      line(`0x${(big + 1000n).toString(16)}`, 'Core_0', 'preempt', '[0/0]TaskA'),
    ].join('\n')
    const trace = await parseBtf(text)
    assert.equal(trace.skippedLines, 2)
    assert.match(trace.meta._timestampWarning, /Skipped 2 line\(s\).*1700000000000000000.*2\^53/)
    assert.equal(trace.tasks.length, 0)
  })

  it('adds no warning for ordinary traces', async () => {
    const text = HEADER + [
      line('100', 'Core_0', 'resume', '[0/0]TaskA'),
      line('0x200', 'Core_0', 'preempt', '[0/0]TaskA'),
    ].join('\n')
    const trace = await parseBtf(text)
    assert.equal(trace.skippedLines, 0)
    assert.equal(trace.meta._timestampWarning, undefined)
  })
})
