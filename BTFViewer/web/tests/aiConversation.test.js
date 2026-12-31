/** The conversation of the AI panel: its whole script, run with Vue and a
 *  stand-in for the server. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { after, describe, it } from 'node:test'
import * as vue from 'vue'
import { parse } from 'vue/compiler-sfc'

const PANEL = new URL('../src/components/AiAssistantPanel.vue', import.meta.url)
const IMPORT_RE = /^import\s+(?:(\w+)|\{([^}]*)\})\s+from\s+'([^']+)'$/gm
const NAMES = [
  'send', 'askNotebook', 'stop', 'clear', 'restoreInvestigation', 'runProseNextStep',
  'updateEvidenceFromToolResult', 'onSaveInvestigationTemplate', 'investigationSnapshot',
  'busy', 'draft', 'messages', 'status', 'investigationPlan', 'userInvestigationTemplates',
]

const stored = new Map()
const realFetch = globalThis.fetch
const realNow = Date.now
Object.defineProperty(globalThis, 'localStorage', {
  configurable: true,
  value: {
    getItem: k => stored.get(k) ?? null,
    setItem: (k, v) => stored.set(k, String(v)),
    removeItem: k => stored.delete(k),
  },
})
after(() => {
  globalThis.fetch = realFetch
  Date.now = realNow
})

const source = parse(readFileSync(PANEL, 'utf8')).descriptor.scriptSetup.content
const imported = {}
for (const [, whole, names, path] of source.matchAll(IMPORT_RE)) {
  if (whole) imported[whole] = {} // a component
  else {
    const module = path === 'vue' ? vue : await import(new URL(path, PANEL))
    for (const item of names.split(',').map(s => s.trim()).filter(Boolean)) {
      const [name, local = name] = item.split(/\s+as\s+/)
      imported[local] = module[name]
    }
  }
}
const code = `${source.replace(IMPORT_RE, '')}\nreturn { ${NAMES.join(', ')}, evidence: () => evidencePayload }`

/** The panel, and `replies`: what the server answers, or a function that does. */
function openPanel(props = {}) {
  const sent = []
  const replies = []
  const emitted = []
  globalThis.fetch = async (url, { body, signal }) => {
    sent.push(JSON.parse(body))
    const next = replies.shift()
    const message = typeof next === 'function' ? await next(signal) : next
    return new Response(JSON.stringify({ choices: [{ message }] }), {
      headers: { 'content-type': 'application/json' },
    })
  }
  const given = vue.reactive({
    panelDocument: { addEventListener() {}, removeEventListener() {}, defaultView: null },
    aiEnabled: true, aiPreset: 'ollama', aiPresets: {}, responseLanguage: 'English',
    aiContextMode: 'balanced', getContext: () => ({ findingsText: '' }), ...props,
  })
  const scope = {
    ...imported,
    defineProps: () => given,
    defineEmits: () => (...args) => emitted.push(args),
    defineExpose: () => {},
  }
  const panel = vue.effectScope().run(
    () => new Function(...Object.keys(scope), code)(...Object.values(scope)))
  const ask = async (query, ...answers) => {
    replies.push(...answers.map(a => (typeof a === 'string' ? { content: a } : a)))
    await panel.send(query)
  }
  return { ...panel, props: given, sent, replies, emitted, ask }
}

const roleTexts = (panel, role) => panel.messages.value
  .filter(m => m.role === role).map(m => String(m.content || ''))

/** An answer with tool calls: `call(name, args)` or `call([name, args], …)`. */
const call = (...calls) => ({
  content: '',
  tool_calls: (Array.isArray(calls[0]) ? calls : [calls]).map(([name, args = {}], i) => ({
    id: `c${i}`, type: 'function', function: { name, arguments: JSON.stringify(args) },
  })),
})

/** An answer that never comes, unless the request is given up. */
const never = signal => new Promise((resolve, reject) => {
  signal.addEventListener('abort', () => reject(new DOMException('Aborted', 'AbortError')))
})

const CASE = {
  v: 1,
  payload: null,
  plan: null,
  messages: [
    { role: 'user', content: 'new question' },
    {
      role: 'assistant',
      content: 'new answer\nCheck it [Run](btfnext:text/0) [Open Statistics](btfstats:section/exec)',
    },
  ],
}

describe('AI conversation', () => {
  it('keeps the step of every Run link', async () => {
    const panel = openPanel()
    await panel.ask('hello', 'One.\nnextstep:{Check mutex blocking}')
    panel.updateEvidenceFromToolResult('rank_root_causes', {
      ok: true, data: { conclusion: 'x', causes: [] },
    })
    await panel.ask('and now', 'Two.\nnextstep:{Check migrations}')
    for (const step of ['Check mutex blocking', 'Check migrations']) {
      const line = roleTexts(panel, 'assistant').join('\n').split('\n').find(l => l.includes(step))
      const index = Number(/btfnext:text\/(\d+)/.exec(line)[1])
      panel.replies.push({ content: 'ok' })
      panel.runProseNextStep(index)
      assert.equal(roleTexts(panel, 'user').at(-1), step)
      while (panel.busy.value) await new Promise(resolve => setTimeout(resolve, 1))
    }
  })

  it('gives each answer its own time', async () => {
    const panel = openPanel()
    let now = 1e12
    Date.now = () => now
    const after = seconds => () => {
      now += seconds * 1000
      return { content: 'Because.' }
    }
    await panel.ask('hello', after(10))
    await panel.ask('and now', after(2))
    Date.now = realNow
    assert.deepEqual(
      panel.messages.value.filter(m => m.turnComplete).map(m => m.analysisElapsedS), [10, 2])
  })

  it('opening a case replaces the whole conversation', async () => {
    const panel = openPanel()
    await panel.ask('old question', 'old answer\nnextstep:{old step}')
    panel.updateEvidenceFromToolResult('investigate', { ok: true, message: 'old conclusion', data: {} })
    panel.investigationPlan.value = { goal: 'old', steps: [{ id: 'x' }] }
    panel.restoreInvestigation(CASE, { replace: true })
    assert.equal(panel.evidence(), null)
    assert.equal(panel.investigationPlan.value, null)
    assert.doesNotMatch(JSON.stringify(panel.investigationSnapshot()), /old/)
    await panel.ask('go on', 'more')
    const sent = panel.sent.at(-1).messages
    assert.deepEqual(sent.slice(1, 3).map(m => [m.role, m.content]), [
      ['user', 'new question'], ['assistant', 'new answer\nCheck it'],
    ])
    assert.doesNotMatch(JSON.stringify(sent), /old (?:question|answer|step|conclusion)/)
  })

  it('a running request does not answer into an opened case', async () => {
    for (const late of [never, () => new Promise(r => setTimeout(r, 5, { content: 'old answer' }))]) {
      const panel = openPanel()
      const running = panel.ask('old question', late)
      while (!panel.sent.length) await new Promise(resolve => setTimeout(resolve, 1))
      panel.restoreInvestigation({
        ...CASE, payload: { conclusion: 'new conclusion', evidence: [{ time: 1, label: 'x' }] },
        messages: CASE.messages.slice(0, 1),
      }, { replace: true })
      await running
      assert.equal(panel.busy.value, false)
      assert.deepEqual(panel.messages.value.map(m => m.content), ['new question'])
      assert.equal(panel.evidence().conclusion, 'new conclusion')
    }
  })

  it('Stop takes effect before the server answers', async () => {
    const panel = openPanel()
    const running = panel.ask('hello', never)
    while (!panel.sent.length) await new Promise(resolve => setTimeout(resolve, 1))
    panel.stop()
    await running
    assert.equal(panel.busy.value, false)
    assert.equal(panel.status.value, 'Stopped.')
  })

  it('a template of an investigation has its tools', async () => {
    const panel = openPanel()
    const save = () => {
      globalThis.window = { prompt: () => 'Mine' }
      try {
        panel.onSaveInvestigationTemplate()
      } finally {
        delete globalThis.window
      }
      return panel.userInvestigationTemplates.value.at(-1).steps
    }
    panel.investigationPlan.value = { steps: [{ id: 'findings' }, { id: 'narrow' }, { id: 'validate' }] }
    panel.messages.value = [
      ['investigate', 'applied'], ['search_timeline', 'failed'],
      ['correlate_events', 'applied'], ['investigate', 'applied'],
    ].map(([name, status]) => ({ role: 'assistant', content: '', tools: [{ name, status }] }))
    assert.deepEqual(save(), ['investigate', 'correlate_events'])
    // The plan of an investigation mode is a list of tools already.
    panel.investigationPlan.value = { steps: [{ id: 'detect_anomalies' }, { id: 'investigate' }] }
    assert.deepEqual(save(), ['detect_anomalies', 'investigate'])
  })

  it('a reply may name any task of the trace', async () => {
    const panel = openPanel({
      getContext: () => ({ findingsText: '1. [INFO] CS[4] is busy', tasks: ['CS[4]', 'PF[53]', 'Tmr Svc[5]'] }),
    })
    await panel.ask('hello', 'PF[53] and Tmr Svc[5] wait, not Ghost[9].')
    assert.deepEqual(panel.evidence().validation.flags, ['unknown task Ghost[9]'])
  })

  it('keeps templates with non-Latin names apart', () => {
    const panel = openPanel()
    for (const name of ['遷移分析', '鎖定分析']) {
      globalThis.window = { prompt: () => name }
      try {
        panel.onSaveInvestigationTemplate()
      } finally {
        delete globalThis.window
      }
      assert.equal(panel.status.value, `Saved template “${name}”.`)
    }
    assert.deepEqual(panel.userInvestigationTemplates.value.map(t => t.label).slice(-2), ['遷移分析', '鎖定分析'])
  })

  it('a reply time outside the asked trace is flagged', async () => {
    let ctx = { findingsText: '', timeMin: 1000, timeMax: 2000 }
    const panel = openPanel({ getContext: () => ctx })
    await panel.ask('hello', 'See jump:1500 and jump:99999999999999.')
    assert.deepEqual(panel.evidence().validation.flags, ['timestamp outside the trace'])
    assert.equal(panel.evidence().coverage.timeline_verified, 1)
    // Another tab comes to the front before the answer.
    await panel.ask('and now', () => {
      ctx = { findingsText: '', timeMin: 5000, timeMax: 6000 }
      return { content: 'See jump:1500.' }
    })
    assert.deepEqual(panel.evidence().validation.flags, [])
    // A comparison is about two traces: its context has no time range.
    panel.replies.push({ content: 'See jump:9.' })
    await panel.send('compare them', { findingsText: 'CSV' })
    assert.deepEqual(panel.evidence().validation.flags, [])
  })

  it('redaction knows all tasks of the trace', async () => {
    const panel = openPanel({
      aiPreset: 'custom', aiPresets: { custom: { baseUrl: 'https://ai.example.test/v1', model: 'm', apiKey: 'k' } },
      aiRedactTaskNames: true,
      getContext: () => ({ findingsText: 'Tmr Svc[5] waits', tasks: ['Engine[1]', 'Tmr Svc[5]', 'Logger'] }),
    })
    await panel.ask('Engine and Logger, tell me more', 'ok')
    const sent = JSON.stringify(panel.sent[0].messages.slice(1))
    assert.doesNotMatch(sent, /Engine|Logger|Svc/)
    assert.match(sent, /Task-1 waits/)
    assert.match(sent, /Task-2 and Task-3, tell me more/)
  })

  it('task aliases last as long as the chat', async () => {
    let findingsText = 'Low[7] waits'
    const panel = openPanel({
      aiPreset: 'custom', aiPresets: { custom: { baseUrl: 'https://ai.example.test/v1', model: 'm', apiKey: 'k' } },
      aiRedactTaskNames: true,
      getContext: () => ({ findingsText, tasks: ['VeryLongName[9]', 'Low[7]'] }),
    })
    const texts = () => panel.sent.at(-1).messages.slice(1).map(m => m.content).join('\n')
    await panel.ask('Why Low?', 'Task-1 is late.')
    findingsText = 'VeryLongName[9] waits'
    await panel.ask('And VeryLongName versus Low[7]?', 'ok')
    assert.match(texts(), /Why Task-1\?/)
    assert.match(texts(), /Task-2 waits/)
    assert.match(texts(), /And Task-2 versus Task-1\?/)
    panel.clear()
    await panel.ask('Why VeryLongName?', 'ok')
    assert.match(texts(), /Why Task-1\?/)
  })

  it('redaction covers tool results and history', async () => {
    const asked = []
    const cloud = { aiPreset: 'custom', aiPresets: { custom: { baseUrl: 'https://ai.example.test/v1', model: 'm', apiKey: 'k' } } }
    const props = {
      aiRedactTaskNames: true,
      getContext: () => ({ findingsText: 'Motor[7] waits', tasks: ['Motor[7]', 'Pump[8]'] }),
      getTaskNames: () => ['感測[9]'],
      executeTools: calls => calls.map((c) => {
        asked.push(c.arguments.task)
        return { ok: true, message: '2 slices for Motor[7]', data: { task: 'Motor[7]', next: 'Pump[8]' } }
      }),
    }
    const panel = openPanel({ ...props, ...cloud })
    await panel.ask('Why Motor?', call('query_raw_metric', { task: 'Task-1', metric: 'execution' }), 'Task-1 is late.')
    await panel.ask('And 感測[9]?', 'ok')
    assert.deepEqual(asked, ['Motor[7]'])
    assert.equal(panel.sent.length, 3)
    const text = JSON.stringify(panel.sent.map(s => s.messages.filter(m => m.role !== 'system')))
    assert.doesNotMatch(text, /Motor|Pump|感測/)
    assert.match(text, /2 slices for Task-1/)
    // A server on this computer gets the real names.
    const local = openPanel(props)
    await local.ask('Why Motor?', call('query_raw_metric', { task: 'Motor[7]', metric: 'execution' }), 'Late.')
    assert.match(JSON.stringify(local.sent.at(-1)), /2 slices for Motor\[7\]/)
  })

  it('redaction covers names without an id in an older chat', async () => {
    const props = {
      aiPreset: 'custom', aiPresets: { custom: { baseUrl: 'https://ai.example.test/v1', model: 'm', apiKey: 'k' } },
      aiRedactTaskNames: false,
      getContext: () => ({ findingsText: 'High[3]: High share', tasks: ['Motor[7]', 'Pump[8]', 'High[3]'] }),
    }
    const history = panel => panel.sent.at(-1).messages.filter(m => m.role !== 'system')
    // From a file, and from before the redaction was on.
    const opened = openPanel({ ...props, aiRedactTaskNames: true })
    opened.restoreInvestigation({ v: 1, messages: [
      { role: 'user', content: 'Why does Motor wait for Pump?' },
      { role: 'assistant', content: 'Motor waits because Pump holds it.' },
    ] }, { replace: true })
    await opened.ask('Tell me more', 'ok')
    assert.doesNotMatch(JSON.stringify(history(opened)), /Motor|Pump/)

    const panel = openPanel({ ...props, getTaskNames: () => ['Net[4]'] })
    await panel.ask('Why is Motor late, and Net?', 'Motor waits for Pump, Net for High.')
    Object.assign(panel.props, { aiRedactTaskNames: true, getTaskNames: () => [] }) // Net's trace is closed
    await panel.ask('And Pump?', 'ok')
    const sent = history(panel)
    assert.doesNotMatch(JSON.stringify(sent), /Motor|Pump|Net/)
    // In the findings "High" is a word.
    assert.match(sent[0].content, /Task-\d+: High share/)
  })

  it('a saved chat keeps the time and the tools of its answers', async () => {
    const panel = openPanel({ executeTools: calls => calls.map(() => ({ ok: true })) })
    await panel.ask('hello', call('investigate'), 'Done.')
    while (panel.busy.value) await new Promise(resolve => setTimeout(resolve, 1))
    const saved = panel.investigationSnapshot()
    const asked = saved.messages.filter(m => m.role === 'user').at(-1)
    assert.equal(asked.turn_complete, true) // as in the files of the other apps
    assert.equal(typeof asked.analysis_elapsed_s, 'number')
    // Older versions of the web app wrote other names.
    const old = { ...saved, messages: saved.messages.map(({ turn_complete: done, analysis_elapsed_s: s, ...m }) => (
      done ? { ...m, turnComplete: done, analysisElapsedS: s } : m)) }
    for (const file of [saved, old]) {
      const again = openPanel()
      again.restoreInvestigation(JSON.parse(JSON.stringify(file)), { replace: true })
      assert.equal(again.messages.value.filter(m => m.role === 'user').at(-1).turnComplete, true)
      assert.ok(again.messages.value.some(m => m.tools?.length))
    }
  })

  it('the screen shows the names of redacted tasks', async () => {
    const panel = openPanel({
      aiPreset: 'custom', aiPresets: { custom: { baseUrl: 'https://ai.example.test/v1', model: 'm', apiKey: 'k' } },
      aiRedactTaskNames: true, notebookCollab: { header: {} },
      getContext: () => ({ findingsText: 'Motor[7] waits', tasks: ['Motor[7]', 'Pump[8]'] }),
      executeTools: calls => calls.map(() => ({ ok: true })),
    })
    const proposal = '{"schema": "btf-viewer-nb-proposal/1", "summary": "Task-1 waits",'
      + ' "operations": [{"op": "add_note"}]}'
    await panel.ask('Why Motor?', { ...call('rank_root_causes'), content: 'I look at Task-1.' },
      `Task-1 is late. ${proposal}`)
    const shown = panel.messages.value.map(m => String(m.content || '')).join('\n')
    assert.doesNotMatch(shown, /Task-1/)
    for (const text of ['Why Motor[7]?', 'I look at Motor[7].', 'Motor[7] is late.']) {
      assert.ok(shown.includes(text), text)
    }
    const proposals = panel.emitted.filter(([name]) => name === 'notebook-proposal')
    assert.deepEqual([...new Set(proposals.map(([, p]) => p.summary))], ['Motor[7] waits'])
    // Only on the screen: the model still gets its aliases.
    await panel.ask('And now?', 'Done.')
    const sent = JSON.stringify(panel.sent.map(s => s.messages.filter(m => m.role !== 'system')))
    assert.match(sent, /Task-1 is late\./)
    assert.doesNotMatch(sent, /Motor/)
  })

  it('an error is not answered with the last evidence', async () => {
    const panel = openPanel({
      executeTools: calls => calls.map(() => ({ ok: true, message: 'Mutex stall', data: { causes: [] } })),
    })
    const error = () => { throw new Error('HTTP 503: overloaded') }
    const answers = async (...args) => {
      const before = roleTexts(panel, 'assistant').length
      await panel.ask(...args)
      return roleTexts(panel, 'assistant').slice(before).filter(t => t.trim())
    }
    await answers('Why?', call('rank_root_causes'), 'The mutex stalls.')
    assert.equal(panel.evidence().conclusion, 'Mutex stall')
    let got = await answers('How long does Idle run?', error)
    assert.equal(got.length, 1)
    assert.match(got[0], /^\(Error\) .*HTTP 503: overloaded/)
    // Nor is a question that gets no text.
    got = await answers('How long does Tick run?', '')
    assert.doesNotMatch(got.join('\n'), /Mutex stall/)
    // Evidence of the question itself is shown, and the error too.
    got = await answers('Why again?', call('rank_root_causes'), error)
    assert.equal(got.length, 2)
    assert.match(got[0], /Mutex stall/)
    assert.match(got[1], /^\(Error\) .*HTTP 503: overloaded/)
  })

  it('a failed Notebook question sent again has its digest, but does not show it', async () => {
    const fail = () => { throw new Error('HTTP 503: x') }
    const panel = openPanel({ notebookCollab: { header: {} } })
    const lastSent = () => panel.sent.at(-1).messages.findLast(m => m.role === 'user').content
    panel.replies.push(fail)
    await panel.askNotebook('Why Motor?', 'DIGEST')
    assert.match(lastSent(), /DIGEST/)
    assert.equal(panel.draft.value, 'Why Motor?')
    await panel.ask(null, 'Done.')
    assert.match(lastSent(), /DIGEST/)
    assert.doesNotMatch(JSON.stringify(panel.messages.value), /DIGEST/)
    // Only after an error, and not in a new chat.
    await panel.ask('Why Motor?', 'Done.')
    assert.doesNotMatch(lastSent(), /DIGEST/)
    panel.replies.push(fail)
    await panel.askNotebook('Why Motor?', 'DIGEST')
    panel.clear()
    panel.replies.push({ content: 'Done.' })
    await panel.askNotebook('Why Motor?')
    assert.doesNotMatch(JSON.stringify(panel.sent.at(-1)), /DIGEST/)
  })

  it('a Notebook question that could not be sent leaves no digest to the next question', async () => {
    let broken = true
    const panel = openPanel({
      notebookCollab: { header: {} },
      getContext: () => {
        if (broken) throw new Error('no context')
        return { findingsText: '' }
      },
    })
    await panel.askNotebook('Why Motor?', 'DIGEST')
    broken = false
    await panel.ask('What else?', 'Done.')
    assert.doesNotMatch(JSON.stringify(panel.sent.at(-1)), /DIGEST/)
  })

  it('tools do not run on a trace that was not asked about', async () => {
    const tabs = [
      { trace: {}, name: 'a.btf', ctx: { findingsText: '', timeScale: 'us' } },
      { trace: {}, name: 'b.btf', ctx: { findingsText: '', timeScale: 'ns' } },
    ]
    let front = tabs[0]
    let ran = []
    let kept = 0
    const panel = openPanel({
      getContext: () => front.ctx,
      getActiveTrace: () => front,
      keepUndo: () => { kept += 1 },
      executeTools: calls => calls.map((c) => {
        if (c.error) return { ok: false, message: c.error }
        ran.push(c.name)
        return { ok: true, message: 'done', data: { causes: [] } }
      }),
    })
    const tools = [
      ['add_annotation', { time: 5, note: 'spike' }], ['rank_root_causes'], ['export_report'],
      ['compare_performance', { tab_a: '0', tab_b: '1' }],
    ]
    const results = () => panel.messages.value.findLast(m => m.tools).tools
    await panel.ask('why?', () => {
      front = tabs[1]
      return call(...tools)
    }, 'Go back.')
    assert.deepEqual(ran, ['compare_performance'])
    assert.equal(kept, 0)
    assert.deepEqual(results().map(t => t.status), ['failed', 'failed', 'failed', 'applied'])
    for (const t of results().slice(0, 3)) assert.match(t.result, /^Not run: .*“a\.btf”/)
    // The model hears of it.
    assert.match(JSON.stringify(panel.sent.at(-1).messages), /Not run: the question is about the trace/)
    // Back on that trace the tools run again.
    ran = []
    front = tabs[0]
    await panel.ask('again', call(...tools.slice(0, 2)), 'Done.')
    assert.deepEqual(ran, ['add_annotation', 'rank_root_causes'])
    assert.equal(kept, 1)
    assert.equal(panel.evidence().trace_time_unit, 'us')
  })
})
