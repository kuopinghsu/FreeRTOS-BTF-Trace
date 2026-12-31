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

  // The same cases as tests/test_btf_slice.py.
  it('knows the core when a resume names the task before', async () => {
    const src = [
      '#timeScale us',
      '0,Core_0,0,T,IDLE0,0,resume,',
      '0,Core_1,0,T,IDLE1,0,resume,',
      '100,IDLE1,0,T,Worker[5],0,resume,',
      '200,Worker[5],0,T,IDLE1,0,resume,',
      '300,IDLE0,0,T,Motor[6],0,resume,',
      '400,Motor[6],0,T,IDLE0,0,resume,',
    ].join('\n')
    const whole = await parseBtf(src)
    const runs = (t, lo, hi) => t.segments
      .map((s) => [s.core, s.task, Math.max(s.start, lo), Math.min(s.end, hi)])
      .filter(([, , start, end]) => start < end)
      .map(String).sort()
    for (const lo of [100, 101, 200, 300]) {
      const { text, kept } = filterBtfTextToRange(src, lo, 350, whole)
      const part = await parseBtf(text)
      assert.deepEqual(part.segments.map((s) => String([s.core, s.task, s.start, s.end])).sort(),
        runs(whole, lo, 350), text)
      assert.deepEqual([part.timeMin, part.timeMax], [lo, 350], text)
      // The lines that only tell a core are not counted as events.
      const drawn = text.split('\n').filter((l) => /^\d/.test(l) && Number(l.split(',')[0]) >= lo)
      assert.equal(kept, drawn.length, text)
    }
    // Lines that name the core need no help.
    const named = src.replace('IDLE1,0,T,Worker', 'Core_1,0,T,Worker').replace('Worker[5],0,T', 'Core_1,0,T')
    assert.doesNotMatch(filterBtfTextToRange(named, 100, 150, whole).text.split('150,')[0], /,preempt,/)
  })

  it('reconstruct keeps a run that touches the one before', async () => {
    const trace = await parseBtf([
      '#timeScale us',
      '0,Core_0,0,T,A[1],0,resume,',
      '100,Core_0,0,T,A[1],0,resume,',
      '200,Core_0,0,T,A[1],0,preempt,',
      '200,Core_0,0,T,IDLE,0,resume,',
      '300,Core_0,0,T,IDLE,0,preempt,',
    ].join('\n'))
    const again = await parseBtf(reconstructBtfSlice(trace, 0, 300).text)
    const busy = again.segments.filter((s) => s.task === 'A[1]').reduce((n, s) => n + s.end - s.start, 0)
    assert.equal(busy, 200)
  })

  it('keeps its range when nothing runs at the edges', async () => {
    const range = (t) => [t.timeMin, t.timeMax]
    const src = ['#timeScale us']
    for (let k = 0; k < 10; k++) {
      src.push(`${k * 1000},Core_0,0,T,Ctl[3],0,resume,`, `${k * 1000 + 100},Core_0,0,T,Ctl[3],0,preempt,`)
    }
    const whole = await parseBtf(src.join('\n'))
    assert.deepEqual(range(whole), [0, 9100])
    const { text } = filterBtfTextToRange(src.join('\n'), 500, 1500, whole)
    const part = await parseBtf(text)
    assert.deepEqual(range(part), [500, 1500])
    assert.deepEqual(range(await parseBtf(reconstructBtfSlice(whole, 500, 1500).text)), [500, 1500])
    // A slice of a slice has the inner range, also one written before with both.
    for (const inner of [
      filterBtfTextToRange(text, 800, 1200, part).text,
      reconstructBtfSlice(part, 800, 1200).text,
    ]) {
      assert.equal(inner.split('#sliced').length, 2, inner)
      assert.deepEqual(range(await parseBtf(inner)), [800, 1200])
    }
    assert.deepEqual(range(await parseBtf([
      '#sliced 800-1200', '#sliced 500-1500', '#timeScale us',
      '1000,Core_0,0,T,Ctl[3],0,resume,', '1100,Core_0,0,T,Ctl[3],0,preempt,',
    ].join('\n'))), [800, 1200])
    // Nothing at all happens in it.
    const empty = await parseBtf(filterBtfTextToRange(src.join('\n'), 300, 700, whole).text)
    assert.deepEqual(range(empty), [300, 700])
  })

  it('a wrong range in the header hides nothing', async () => {
    const body = '100,Core_0,0,T,A[1],0,resume,\n200,Core_0,0,T,A[1],0,preempt,\n'
    for (const [value, want] of [
      ['150-160', [100, 200]], ['160-150', [100, 200]], ['x', [100, 200]],
      ['0-9999999999999999999', [100, 200]], ['-5-250', [-5, 250]],
    ]) {
      const t = await parseBtf(`#sliced ${value}\n${body}`)
      assert.deepEqual([t.timeMin, t.timeMax], want, value)
    }
  })

  it('reconstruct keeps priorities and tick numbers', async () => {
    const src = [
      '#timeScale us',
      '1,Core_0,0,T,Low[1],0,preempt,create pri:1',
      '2,Core_0,0,T,High[2],0,preempt,create pri:5',
      '3,Core_0,0,T,Never[0x10],0,preempt,task_create',
      '10,Core_0,0,T,Low[1],0,resume,',
      '100,Core_0,0,STI,TICK,0,trigger,7',
      '101,Core_1,0,STI,TICK,0,trigger,7',
      '150,Core_0,0,STI,task,0,trigger,priority_inherit Low[1] pri:5',
      '160,Core_0,0,T,Late[3],0,preempt,create pri:2',
      '200,Core_0,0,STI,task,0,trigger,priority_disinherit Low[1] pri:1',
      '300,Core_0,0,T,Low[1],0,preempt,',
      '400,Core_0,0,T,After[4],0,preempt,create pri:3',
    ].join('\n')
    const trace = await parseBtf(src)
    const { text } = reconstructBtfSlice(trace, 50, 300)
    const content = (t) => [
      [...t.taskBasePriority], [...t.taskCreateTimes.values()], t.priorityEpisodes.length,
      t.tickStiCounts, t.timeMin, t.timeMax,
    ]
    const rebuilt = content(await parseBtf(text))
    assert.deepEqual(rebuilt, content(await parseBtf(filterBtfTextToRange(src, 50, 300, trace).text)), text)
    assert.deepEqual(rebuilt.slice(1, 4), [[1, 2, 3, 160], 1, [7, 7]])
    assert.match(text, /\n3,Core_0,0,T,Never\[16\],0,preempt,task_create\n/)
  })

  it('reconstruct keeps who took a lock in the tick of a switch', async () => {
    const trace = await parseBtf([
      '#timeScale us',
      '0,Core_0,0,T,A[1],0,resume,',
      '50,Core_0,0,STI,mutex,0,trigger,take 0x10',
      '100,Core_0,0,STI,mutex,0,trigger,give 0x10',
      '100,Core_0,0,T,A[1],0,preempt,',
      '100,Core_0,0,T,B[2],0,resume,',
      '100,Core_0,0,STI,mutex,0,trigger,take 0x10',
      '200,Core_0,0,STI,mutex,0,trigger,give 0x10',
      '300,Core_0,0,T,B[2],0,preempt,',
    ].join('\n'))
    const holds = (t) => [
      t.syncObjects.get('mutex:0x10').holds.map((h) => [h.holderLabel, h.startNs, h.stopNs]),
      t.syncIssues,
    ]
    assert.deepEqual(holds(trace), [[['A[1]', 50, 100], ['B[2]', 100, 200]], []])
    const { text } = reconstructBtfSlice(trace, 0, 300)
    assert.deepEqual(holds(await parseBtf(text)), holds(trace), text)
  })

  it('reconstruct keeps the order within a tick', async () => {
    const whole = await parseBtf([
      '#timeScale us',
      '10,Core_0,0,T,A[1],0,resume,',
      '10,Core_1,0,T,B[2],0,resume,',
      '100,Core_0,0,STI,mutex,0,trigger,take 0x10',
      '100,Core_0,0,STI,mutex,0,trigger,give 0x10',
      '150,Core_0,0,STI,interval_start,0,trigger,x tid:1',
      '160,Core_0,0,STI,interval_stop,0,trigger,x tid:1',
      '160,Core_0,0,STI,interval_start,0,trigger,x tid:1',
      '170,Core_0,0,STI,interval_stop,0,trigger,x tid:1',
      '500,A[1],0,T,[0/3]IDLE,0,resume,',
      '500,B[2],0,T,A[1],0,resume,', // A goes on on the other core
      '900,A[1],0,T,[1/4]IDLE,0,resume,', // both cores idle
      '1000,Core_0,0,T,[0/3]IDLE,0,preempt,',
      '1000,Core_1,0,T,[1/4]IDLE,0,preempt,',
    ].join('\n'))
    const content = (t) => [
      t.segments.map((s) => [s.core, s.task, s.start, s.end].join()).sort(),
      t.intervalInstances.map((i) => [i.startNs, i.stopNs]),
      t.syncIssues.length,
    ]
    assert.deepEqual(content(whole).slice(1), [[[150, 160], [160, 170]], 0])
    assert.ok(content(whole)[0].includes('Core_1,A[1],500,900'))
    const { text } = reconstructBtfSlice(whole, 10, 1000)
    assert.deepEqual(content(await parseBtf(text)), content(whole), text)
  })
})
