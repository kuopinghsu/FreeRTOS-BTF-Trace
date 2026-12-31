import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  ANON_PREFIX,
  anonymizeBtfText,
  anonymizeJsonStrings,
  anonymizeWithMap,
  buildTaskAliasMap,
  reportTextAnonymizer,
  traceTaskAliasMap,
  traceTaskNames,
} from '../src/utils/anonymizeExport.js'

const NAMES = ['ControlTask', 'IdleHook', 'ControlTaskHelper', 'Sensor']

describe('buildTaskAliasMap', () => {
  it('sorts names and numbers them stably', () => {
    assert.deepEqual([...buildTaskAliasMap(NAMES).entries()], [
      ['ControlTask', 'Task-1'],
      ['ControlTaskHelper', 'Task-2'],
      ['IdleHook', 'Task-3'],
      ['Sensor', 'Task-4'],
    ])
  })
  it('dedupes and trims blanks', () => {
    assert.deepEqual([...buildTaskAliasMap(['  A ', 'A', '', null, 'B']).entries()],
      [['A', 'Task-1'], ['B', 'Task-2']])
  })
  it('numbers tasks that never ran after the others', () => {
    assert.deepEqual([...buildTaskAliasMap(['Worker', 'Runner'], ['Assistant', 'Runner']).entries()],
      [['Runner', 'Task-1'], ['Worker', 'Task-2'], ['Assistant', 'Task-3']])
  })
  it('exposes the prefix', () => {
    assert.equal(ANON_PREFIX, 'Task-')
  })
})

describe('traceTaskAliasMap', () => {
  it('covers bare, created-only and note-only names, not IDLE / TICK', () => {
    const map = traceTaskAliasMap({
      taskRepr: new Map([['a', '[0/1]Runner'], ['b', 'Worker[7]'], ['c', '[1/2]IDLE0'], ['d', 'TICK']]),
      taskCreateTimes: new Map([['\x001\x00Runner', 0], ['\x009\x00Assistant', 5], ['Plain', 6]]),
      stiEvents: [
        { target: 'task', note: 'delete Gone[8]' },
        { target: 'task', note: 'resume/isr' },
        { target: 'mutex', note: 'create Other[3]' },
      ],
    })
    assert.deepEqual([...map.keys()], ['Runner', 'Worker', 'Assistant', 'Gone', 'Plain'])
  })
  it('copes with an empty trace', () => {
    assert.equal(traceTaskAliasMap(null).size, 0)
  })
})

describe('traceTaskNames', () => {
  it('has the display names of all tasks, also of those that never ran', () => {
    const one = {
      taskRepr: new Map([['\x001\x00Runner', '[0/1]Runner'], ['Logger', 'Logger']]),
      taskCreateTimes: new Map([['\x001\x00Runner', 0], ['\x009\x00Assistant', 5]]),
      stiEvents: [
        { target: 'task', note: 'delete Gone[8]' },
        { target: 'task', note: 'suspend Runner[1]' },
        { target: 'task', note: 'resume/isr' },
        { target: 'mutex', note: 'create Other[3]' },
      ],
    }
    const names = ['Runner[1]', 'Logger', 'Assistant[9]', 'Gone[8]']
    assert.deepEqual(traceTaskNames(one), names)
    const two = { taskRepr: new Map([['Logger', 'Logger'], ['b', 'Worker[7]']]) }
    assert.deepEqual(traceTaskNames(one, two, null), [...names, 'Worker[7]'])
  })
})

describe('reportTextAnonymizer', () => {
  it('replaces names inside joined labels, not inside words', () => {
    const anon = reportTextAnonymizer(buildTaskAliasMap(['A', 'CS', 'Runner']))
    assert.equal(anon('Runner_loop, CS[7]→CS[8]: CSV Average'), 'Task-3_loop, Task-2[7]→Task-2[8]: CSV Average')
    assert.equal(anon('A A'), 'Task-1 Task-1')
    assert.equal(anon(''), '')
  })
  it('replaces each name once', () => {
    assert.equal(reportTextAnonymizer(buildTaskAliasMap(['Task-2', 'Zed']))('Zed'), 'Task-2')
  })
  it('leaves text alone without names', () => {
    assert.equal(reportTextAnonymizer(new Map())('Runner'), 'Runner')
  })
})

describe('anonymizeWithMap', () => {
  const m = buildTaskAliasMap(NAMES)

  it('anonymizes adjacent names with punctuation boundaries', () => {
    const aliases = buildTaskAliasMap(['[T]'])
    assert.equal(anonymizeWithMap('[T][T] [T]Extra', aliases), 'Task-1Task-1 [T]Extra')
  })

  it('replaces whole tokens only', () => {
    assert.equal(
      anonymizeWithMap('ControlTaskHelper ran after ControlTask', m),
      'Task-2 ran after Task-1',
    )
  })

  // The same cases as tests/test_anonymize_export.py.
  it('replaces a name before punctuation', () => {
    const aliases = buildTaskAliasMap(['Alpha', 'Beta'])
    for (const [text, want] of [
      ['Tasks: Beta, Alpha. Inspect', 'Tasks: Task-2, Task-1. Inspect'],
      ['Ends with Alpha.', 'Ends with Task-1.'],
      ['Alpha... Beta?', 'Task-1... Task-2?'],
      ['Alpha->Beta', 'Task-1->Task-2'],
      ['Alpha.x Alpha-2 x.Alpha x-Alpha', 'Alpha.x Alpha-2 x.Alpha x-Alpha'],
    ]) assert.equal(anonymizeWithMap(text, aliases), want)
  })

  it('rewrites BTF csv lines', () => {
    const line = '1000,Core_0,0,T,ControlTask,0,resume,\n2000,Core_0,0,T,Sensor,0,preempt,'
    const out = anonymizeBtfText(line, m)
    assert.ok(out.includes(',T,Task-1,0,resume,'))
    assert.ok(out.includes(',T,Task-4,0,preempt,'))
    assert.ok(!out.includes('ControlTask'))
  })

  it('passes through empty text / empty map', () => {
    assert.equal(anonymizeWithMap('ControlTask', new Map()), 'ControlTask')
    assert.equal(anonymizeWithMap('', m), '')
  })
})

// Tasks named like words of the formats. Same data in Python and Rust.
describe('names that are also words of the formats', () => {
  it('leaves the BTF fields alone', () => {
    const m = buildTaskAliasMap(['Worker', 'display', 'mutex', 'resume', 'us'])
    const src = [
      '#timeScale us',
      '#note Worker is late',
      '0,Core_0,0,C,Core_0,0,set_frequency,20',
      '0,Core_0,0,T,[0/1]mutex,0,preempt,create pri:4',
      '10,Core_0,0,T,[0/1]mutex,0,resume,',
      '20,[0/1]mutex,0,T,[0/2]resume,0,resume,',
      '25,Core_0,0,STI,mutex,0,trigger,take 0x10',
      '30,Core_0,0,STI,task,0,trigger,resume [0/2]resume',
      '40,Core_0,0,STI,task,0,trigger,set_priority Worker pri:5',
      '50,Core_0,0,STI,interval_start,0,trigger,display tid:1',
      '60,Core_0,0,STI,Worker,0,trigger,us, display',
      'bad line Worker',
    ]
    const want = [
      '#timeScale us',
      '#note Task-1 is late',
      '0,Core_0,0,C,Core_0,0,set_frequency,20',
      '0,Core_0,0,T,[0/1]Task-3,0,preempt,create pri:4',
      '10,Core_0,0,T,[0/1]Task-3,0,resume,',
      '20,[0/1]Task-3,0,T,[0/2]Task-4,0,resume,',
      '25,Core_0,0,STI,mutex,0,trigger,take 0x10',
      '30,Core_0,0,STI,task,0,trigger,resume [0/2]Task-4',
      '40,Core_0,0,STI,task,0,trigger,set_priority Task-1 pri:5',
      '50,Core_0,0,STI,interval_start,0,trigger,Task-2 tid:1',
      '60,Core_0,0,STI,Task-1,0,trigger,Task-5, Task-2',
      'bad line Task-1',
    ]
    assert.deepEqual(anonymizeBtfText(src.join('\n'), m).split('\n'), want)
  })
  it('leaves the Perfetto codes alone', () => {
    const m = new Map([['X', 'A'], ['task', 'B']])
    assert.deepEqual(anonymizeJsonStrings({ ph: 'X', cat: 'task', name: 'X' }, m), { ph: 'X', cat: 'task', name: 'A' })
    const fixed = { s: 't', displayTimeUnit: 'ns', timeScale: 'us', time_scale: 'us' }
    assert.deepEqual(
      anonymizeJsonStrings({ ...fixed, name: 't' }, new Map([['t', 'A'], ['ns', 'B'], ['us', 'C']])),
      { ...fixed, name: 'A' },
    )
  })
})

describe('anonymizeJsonStrings', () => {
  const m = buildTaskAliasMap(NAMES)
  it('rewrites strings recursively, leaves other values', () => {
    const out = anonymizeJsonStrings({
      title: 'ControlTask misses deadline',
      rows: [{ label: 'Sensor', n: 3 }],
      nested: { note: 'see IdleHook' },
      keep_number: 42,
    }, m)
    assert.equal(out.title, 'Task-1 misses deadline')
    assert.equal(out.rows[0].label, 'Task-4')
    assert.equal(out.rows[0].n, 3)
    assert.equal(out.nested.note, 'see Task-3')
    assert.equal(out.keep_number, 42)
  })
})
