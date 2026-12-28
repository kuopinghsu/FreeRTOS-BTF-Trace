import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { filterBtfTextToRange, reconstructBtfSlice } from '../src/utils/btfSlice.js'

const SRC = [
  '#version 1.0.0',
  '#timeScale us',
  '0,Core_0,0,C,1000000',
  '100,Core_0,0,T,Worker,0,resume,',
  '150,Core_0,0,T,Worker,0,preempt,',
  '200,Core_0,0,T,Worker,0,resume,',
  '250,Core_0,0,STI,ERR,0,trigger,boom',
  '300,Core_0,0,T,Worker,0,preempt,',
].join('\n')

describe('btfSlice', () => {
  it('keeps meta, C rows, and in-range events', () => {
    const { text, kept } = filterBtfTextToRange(SRC, 200, 250)
    assert.match(text, /#version 1\.0\.0/)
    assert.match(text, /#sliced 200-250/)
    assert.match(text, /0,Core_0,0,C,1000000/)
    assert.match(text, /200,Core_0,0,T,Worker,0,resume,/)
    assert.match(text, /250,Core_0,0,STI,ERR,0,trigger,boom/)
    assert.doesNotMatch(text, /100,Core_0,0,T,Worker,0,resume,/)
    assert.equal(kept, 2)
  })

  it('swaps inverted ranges', () => {
    const { kept, text } = filterBtfTextToRange(SRC, 250, 200)
    assert.equal(kept, 2)
    assert.match(text, /#sliced 200-250/)
  })

  it('keeps the tasks that run at the edges', async () => {
    const src = [
      '#timeScale us',
      '0,Core_0,0,T,A[1],0,preempt,create pri:3',
      '0,Core_0,0,T,B[2],0,preempt,create pri:4',
      '10,Core_0,0,T,A[1],0,resume,',
      '1000,A[1],0,T,B[2],0,resume,',
      '1100,B[2],0,T,A[1],0,resume,',
      '2000,Core_0,0,T,A[1],0,preempt,',
    ].join('\n')
    const part = (t, lo, hi) => t.segments
      .map((s) => [s.core, s.task, Math.max(s.start, lo), Math.min(s.end, hi)])
      .filter(([, , start, end]) => start < end)
      .sort((x, y) => x[2] - y[2])
    const whole = await parseBtf(src)
    for (const [lo, hi] of [[500, 1500], [1000, 1100], [200, 300], [1050, 2000], [10, 1050]]) {
      const { text } = filterBtfTextToRange(src, lo, hi, whole)
      const t = await parseBtf(text)
      assert.deepEqual(part(t, lo, hi), part(whole, lo, hi), text)
      assert.deepEqual([t.timeMin, t.timeMax], [lo, hi], text)
      assert.deepEqual(t.taskBasePriority, whole.taskBasePriority)
    }
  })

  it('reconstructs a slice from segments and STI', () => {
    const { text, kept } = reconstructBtfSlice({
      timeScale: 'us',
      meta: { creator: 'test' },
      segments: [{ task: 'Worker', start: 100, end: 400, core: 'Core_0' }],
      stiEvents: [{ time: 220, core: 'Core_0', target: 'ERR', event: 'trigger', note: 'boom' }],
      tickStiTimes: [],
      taskRepr: { Worker: 'Worker' },
    }, 150, 250)
    assert.match(text, /#creator test/)
    assert.match(text, /#sliced 150-250/)
    assert.match(text, /150,Core_0,0,T,Worker,0,resume,/)
    assert.match(text, /250,Core_0,0,T,Worker,0,preempt,/)
    assert.match(text, /220,Core_0,0,STI,ERR,0,trigger,boom/)
    assert.equal(kept, 3)
  })
})
