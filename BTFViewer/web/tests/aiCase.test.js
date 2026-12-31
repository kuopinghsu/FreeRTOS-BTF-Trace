import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  accumulateCost,
  addUserInvestigationTemplate,
  anonymizeChatMessages,
  applyCloudPrivacy,
  restoreTaskNames,
  applyExperimentToHypotheses,
  experimentPercentsFromCompare,
  formatPrivacyChip,
  formatRequestContextText,
  sanitizeAnnotationsText,
  shouldConfirmInterpretedQuery,
  VALIDATE_EXPERIMENT_PROMPT,
  buildInvestigationCase,
  buildValidationCatalog,
  classifyPrivacy,
  dumpInvestigationSession,
  dumpUserInvestigationTemplates,
  emptyCostMeter,
  investigationSessionHasChat,
  parseInvestigationSession,
  evidenceQualityFromScore,
  extractClaims,
  historicalKnowledgeForFinding,
  newUserHistoricalEntry,
  savedKnowledgeForResult,
  withoutSavedKnowledge,
  inferModelCapability,
  interpretQuestion,
  investigationModePrompt,
  investigationGuideStage,
  newUserInvestigationTemplate,
  parseUserInvestigationTemplates,
  statusWithCost,
  formatCostStatus,
  formatContextUsageStatus,
  compactFindingsText,
  focusTitlesFromSummary,
  compactChatHistory,
  compactToolResultPayload,
  computeEvidenceCoverage,
  investigationContextSummary,
  normalizeAiContextMode,
  aiContextModeSettingsOverview,
  toolNamesForContextMode,
  clampAiSplitBottom,
  metricMentioned,
  NEXT_STEP_LIMIT_MAX,
  normalizeNextSteps,
  scoreAdversarialMetrics,
  scoreBenchmarkCase,
  computeNextSteps,
  validateAiResponse,
  AI_EMPTY_REPLY_NUDGE,
  AI_TOOL_ROUND_LIMIT_PROMPT,
  withAiLanguageReminder,
} from '../src/utils/aiCase.js'
import { buildAiUserMessage } from '../src/utils/aiClient.js'
import {
  buildInvestigateContext,
  extractEvidencePanelPayload,
  evidenceDuration,
  formatEvidencePanelMarkdown,
  mergeEvidencePanelPayload,
} from '../src/utils/aiInvestigation.js'

describe('aiCase investigation lifecycle', () => {
  it('shows durations in the unit of the trace', () => {
    const ev = { time: 1013196, start: 1013196, stop: 1013696 }
    assert.equal(evidenceDuration(ev, '', 'us'), '500 µs')
    assert.equal(evidenceDuration(ev, '', 'ns'), '500 ns')
    assert.equal(evidenceDuration({ gap: 42000 }, '', 'us'), '42 ms')
    assert.equal(evidenceDuration({}, 'exec dur=12.5', 'ms'), '12.5 ms')
    assert.equal(evidenceDuration({ start: 5, stop: 5 }, '', 'us'), '')
    // Saved by an earlier version: the unit is not known.
    assert.equal(evidenceDuration(ev, '', ''), '500')
    assert.equal(evidenceDuration({ duration: 2500.4 }, '', ''), '2500')
    const md = formatEvidencePanelMarkdown({ evidence: [{ label: 'gap', ...ev }], trace_time_unit: 'us' }, 'English')
    assert.match(md, /\| 500 µs \|/)
    // Evidence that is carried over keeps its unit.
    const prev = { conclusion: 'x', evidence: [{ label: 'gap', ...ev }], trace_time_unit: 'us' }
    assert.equal(mergeEvidencePanelPayload(prev, { conclusion: 'y', trace_time_unit: 'ns' }).trace_time_unit, 'us')
  })

  it('builds a case with quality band and falsify checks', () => {
    const ctx = buildInvestigateContext([
      {
        id: 'f1',
        severity: 'warning',
        title: 'Excessive bouncing / core thrashing',
        text: 'CS[22] migrates heavily',
        evidence: [{ label: 'migrations: burst', time: 1.08 }],
      },
    ], 'f1')
    const payload = extractEvidencePanelPayload('investigate', { ok: true, ...ctx })
    assert.ok(payload.evidence_quality)
    assert.ok(payload.investigation_case)
    assert.ok(payload.investigation_case.falsify?.supporting?.length)
    const caseObj = buildInvestigationCase(ctx)
    assert.ok(caseObj.falsification.supporting.some(s => String(s).includes('migrations')))
    const md = formatEvidencePanelMarkdown(payload, 'English')
    assert.match(md, /Evidence Quality/)
    assert.match(md, /Historical knowledge/)
    assert.match(md, /btfhyp:supported/)
    assert.match(md, /btfhyp:compare\/all/)
    assert.match(md, /Direct evidence/)
    assert.match(md, /\*\*Verdict:\*\*/)
    assert.match(md, /Investigation details/)
    assert.match(md, /Supporting evidence/)
    assert.match(md, /Missing evidence|missing evidence|Checks/)
  })

  it('flags invented tasks and out-of-window jumps', () => {
    const report = validateAiResponse(
      'Ghost[99] at jump:9.9 stalled CS[22]',
      { tasks: ['CS[22]'], cursor_lo: 1, cursor_hi: 2 },
    )
    assert.equal(report.ok, false)
    assert.ok(report.unverified >= 1)
  })

  it('uses timed evidence when reply claims are unverified', () => {
    const ev = [
      { label: 'migrations: burst', time: 1487000 },
      { label: 'ready: wake', time: 1487100 },
    ]
    const unverified = [{ kind: 'task', value: 'InventedTask', ok: false }]
    const cov = computeEvidenceCoverage({ claims: unverified, evidence: ev })
    assert.ok((Number(cov.percent) || 0) > 0)
    const empty = computeEvidenceCoverage({ claims: unverified, evidence: [] })
    assert.equal(Number(empty.percent) || 0, 0)
  })

  it('accepts in-scope claims', () => {
    const report = validateAiResponse(
      'CS[22] migrates at jump:1.5',
      { tasks: ['CS[22]'], cursor_lo: 1, cursor_hi: 2 },
    )
    assert.equal(report.ok, true)
  })

  it('maps score to a qualitative band (not a probability)', () => {
    const q = evidenceQualityFromScore(82, [
      { label: 'Direct evidence times (jump:TIME)', delta: 40 },
    ])
    assert.ok(q.band)
    assert.ok(!String(q.bar).includes('%'))
  })

  it('interprets a latency question as diagnose', () => {
    const q = interpretQuestion('Why did TaskA become slow?')
    assert.equal(q.mode, 'diagnose')
    assert.ok(q.scope.includes('blocking') || q.scope.includes('execution'))
  })

  it('classifies local vs cloud privacy', () => {
    assert.equal(classifyPrivacy({ cloud: false }).level, 'local')
  })

  it('recommends a larger model for 3B-class ids', () => {
    const cap = inferModelCapability('phi4-mini:3.8b')
    assert.ok(cap.recommended)
    assert.match(String(cap.recommended), /7b/i)
  })

  it('recommends a larger model only for small local ones', () => {
    for (const name of [
      'gemini-flash-lite-latest', 'gemini-2.5-pro', 'gpt-4o-mini', 'qwen3:30b-a3b', 'qwen3.6:35b-a3b',
      'dolphin-mixtral:8x7b', 'dolphin3:8b', 'qwen2.5:7b', 'exaone3.5:7.8b',
    ]) assert.equal(inferModelCapability(name).recommended, '', name)
    assert.equal(inferModelCapability('MiniMax-M2', { endpointIsLocal: false }).recommended, '')
    for (const name of ['phi4-mini:3.8b', 'phi3', 'llama3.2:3b', 'gemma3:1b']) {
      assert.match(inferModelCapability(name).recommended, /qwen2\.5:7b/, name)
    }
  })

  it('keeps the aliases in the next question', () => {
    const ask = (query, mapping) => applyCloudPrivacy('Med[1] Low[2]', query, {
      taskNames: ['Low[2]', 'Med[1]', 'Runner[7]'], endpointIsLocal: false, redactTaskNames: true, mapping,
    })
    const first = ask('why Med[1]?')
    const second = ask('and Runner[7]?', first.mapping)
    assert.equal(second.findings_text, first.findings_text)
    assert.equal(second.query, 'and Task-3?')
  })

  it('treats Statistics page aliases as required_metrics hits', () => {
    assert.equal(metricMentioned('Open Period/Jitter next.', 'period / jitter'), true)
    assert.equal(metricMentioned('See Waiter x Owner.', 'waiter × owner'), true)
    assert.equal(metricMentioned('Task-Core share is uneven.', 'task × core'), true)
    assert.equal(metricMentioned('No page named.', 'timeline anomalies'), false)
    const hit = scoreBenchmarkCase({
      finding_types: ['jitter'],
      tasks: ['Periodic[4]'],
      root_cause_class: 'jitter',
      evidence: { required_metrics: ['period / jitter'] },
    }, {
      actualFindingIds: ['jitter'],
      actualTasks: ['Periodic[4]'],
      actualConclusion: 'Periodic[4] Open Period/Jitter. Confidence: Medium.',
    })
    assert.equal(hit.parts.evidence, 100)
  })

  it('extracts jump times and task names', () => {
    const claims = extractClaims('CS[22] at jump:1083 blocking')
    assert.ok(claims.tasks.includes('CS[22]'))
    assert.ok(claims.jumps.includes(1083))
    assert.ok(claims.metrics.includes('blocking'))
  })

  it('knows task names with spaces in a reply', () => {
    const flags = text => validateAiResponse(text, { knownTasks: ['Tmr Svc[5]'] }).flags
    assert.deepEqual(flags('Tmr Svc[5] waits for Svc[5].'), [])
    assert.deepEqual(flags('Svc[5] waits.'), ['unknown task Svc[5]'])
  })

  it('flags a time outside the trace', () => {
    const text = 'It stalls at jump:1500 and jump:99999999999999'
    for (const knownTimes of [[], [1500]]) {
      const report = validateAiResponse(text, { knownTimes, traceLo: 1000, traceHi: 2000 })
      assert.equal(report.unverified, 1)
      assert.match(report.flags[0], /outside the trace/)
      const cov = computeEvidenceCoverage({ claims: report.claims })
      assert.equal(cov.timeline_verified, 1)
      assert.equal(cov.unverified_assumptions, 1)
    }
    const catalog = buildValidationCatalog({
      evidence: [{ time: 1500 }], cursorLo: 1200, cursorHi: 1800, traceLo: 1000, traceHi: 4000,
    })
    assert.deepEqual(validateAiResponse('jump:3000', catalog).flags, ['jump:3000 outside cursor window'])
    assert.deepEqual(validateAiResponse('jump:5000', catalog).flags, ['jump:5000 outside the trace'])
  })

  it('coverage does not fall with more evidence', () => {
    const coverage = n => computeEvidenceCoverage({
      evidence: Array.from({ length: n }, (_, i) => ({ time: i })),
    })
    assert.deepEqual([3, 7, 15, 20].map(n => coverage(n).percent), [43, 100, 100, 100])
    assert.equal(coverage(3).directly_observed, '3/7')
    assert.equal(coverage(20).directly_observed, '20/20')
  })

  it('reads the kind of a question from words, not parts of words', () => {
    for (const [question, kind] of [
      ['Why did the spinlock wait so long?', 'diagnose'],
      ['How long does the spinlock take, it is slow', 'diagnose'],
      ['Why is Ping[4] slow?', 'diagnose'],
      ['Why is Runner slow after boot?', 'diagnose'],
      ['Why does Worker[3] stop after 5 ms?', 'diagnose'],
      ['Why does B run late after A releases the mutex?', 'diagnose'],
      ['What does Compare[1] do?', 'quick'],
      ['Why is Runner still slow although I pinned it?', 'diagnose'],
      ['Should I pin Runner to core 1?', 'optimize'],
      ['Would core pinning help?', 'optimize'],
      ['How can I make the slow task faster?', 'optimize'],
      ['How can I fix the deadline miss after boot?', 'diagnose'],
      ['How do I fix the jitter after 5 ms?', 'diagnose'],
      ['Is it still late after the fix?', 'compare'],
      ['What changed after our last patch?', 'compare'],
      ['Compare the two traces', 'compare'],
      ['Trace A vs. trace B', 'compare'],
      ['What is the before/after difference?', 'compare'],
      ['What got slower after the new firmware?', 'compare'],
      ['Which tasks were late in the old build but not after?', 'compare'],
      ['Write a report on why it stalls', 'report'],
    ]) assert.equal(interpretQuestion(question).kind, kind, question)
  })

  it('tells saved templates apart by name', () => {
    let items = []
    for (const name of ['中斷延遲', '排程分析', 'CPU 延遲', 'CPU 分析', 'cpu  分析']) {
      items = parseUserInvestigationTemplates(dumpUserInvestigationTemplates(
        addUserInvestigationTemplate(items, name, ['investigate'])))
    }
    assert.deepEqual(items.map(it => it.label), ['中斷延遲', '排程分析', 'CPU 延遲', 'cpu  分析'])
    assert.equal(new Set(items.map(it => it.id)).size, 4)
  })

  it('a long session keeps the newest messages', () => {
    const messages = []
    for (let i = 0; i < 20; i++) {
      messages.push({ role: 'user', content: `question ${i}` })
      messages.push({ role: 'assistant', content: `answer ${i} ${'x'.repeat(5000)}` })
    }
    const restore = list => parseInvestigationSession(
      dumpInvestigationSession({ messages: list })).messages.map(m => m.content)
    const kept = restore(messages)
    assert.ok(kept.length > 0 && kept.length < 40)
    assert.deepEqual(kept, messages.slice(-kept.length).map(m => m.content))
    // Only 8,000 characters of a message are stored, so only they count.
    assert.deepEqual(restore([
      { role: 'user', content: 'y'.repeat(80001) }, { role: 'assistant', content: 'hi' },
    ]).map(c => c.length), [8000, 2])
  })

  it('shortens the history in every reply language', () => {
    for (const lang of ['English', 'Deutsch', 'Traditional Chinese (繁體中文)']) {
      const chat = []
      for (let i = 0; i < 10; i++) {
        chat.push({ role: 'user', content: buildAiUserMessage(
          `question ${i}: why the tool-call limit?`, { replyLanguage: lang }) })
        chat.push({ role: 'assistant', content: `answer ${i}` })
      }
      // Messages of the viewer itself are no questions.
      for (const text of ['', AI_TOOL_ROUND_LIMIT_PROMPT, AI_EMPTY_REPLY_NUDGE]) {
        const content = withAiLanguageReminder(text, lang)
        if (content) chat.push({ role: 'user', content })
      }
      for (const [mode, turns] of [['compact', 2], ['balanced', 6]]) {
        const sent = compactChatHistory(chat, mode).map(m => m.content).join(' ')
        assert.deepEqual(
          [...Array(10).keys()].filter(i => sent.includes(`question ${i}:`)),
          [...Array(10).keys()].slice(10 - turns), `${lang} ${mode}`)
      }
    }
  })

  it('redacts every way to write a task', () => {
    const res = applyCloudPrivacy(
      'Tmr Svc[5] blocked by Runner[1]; High latency; _pump[6], 感測[7], '
      + 'Net/Rx[8], Logger; IDLE0 90%, TICK',
      'Why does Runner preempt Tmr Svc? 為什麼Runner比感測慢? Runners, '
      + 'Work, Work[3], Runner[99], Ghost[4]', {
        taskNames: ['Runner[1]', 'Tmr Svc[5]', '_pump[6]', '感測[7]', 'Net/Rx[8]',
          'High[9]', 'Work[2]', 'Work[3]', 'Logger', 'IDLE0', 'TICK'],
        endpointIsLocal: false,
        redactTaskNames: true,
      })
    assert.equal(
      res.findings_text,
      'Task-1 blocked by Task-2; High latency; Task-3, Task-4, Task-5, Task-6; IDLE0 90%, TICK')
    assert.equal(
      res.query,
      'Why does Task-2 preempt Task-1? 為什麼Task-2比Task-4慢? Runners, Task-7, Task-8, Task-9, Task-10')
    assert.equal(res.mapping['Tmr Svc[5]'], 'Task-1')
    assert.equal(new Set(Object.values(res.mapping)).size, 10)
  })

  it('redaction covers tool calls and results', () => {
    const names = ['Motor[7]', 'High[3]', '_pump[4]', '感測[5]', 'Net/Rx[6]', 'idle0']
    const result = {
      ok: true,
      message: '3 slices for Motor[7]\nMotor woke _pump[4]',
      data: {
        task_key: '\x007\x00Motor',
        confidence: 'High',
        idle: 'idle0',
        tasks: { '感測[5]': 1, 'Net/Rx[6]': 2, 'High[3]': 3 },
        mermaid: 'A["Focus Motor7"]\nB["Motor\'7\'"]',
      },
    }
    const messages = [
      { role: 'system', content: 'Name tasks like Motor[7].' },
      { role: 'user', content: 'Why Task-1?' },
      { role: 'assistant', content: null, tool_calls: [{
        id: 'c1', type: 'function', extra: 1,
        function: { name: 'investigate', arguments: '{"task":"Task-1"}' },
      }] },
      { role: 'tool', tool_call_id: 'c1', name: 'investigate', content: JSON.stringify(result) },
      { role: 'assistant', content: 'Motor[7] is late.' },
    ]
    const { messages: sent, mapping } = anonymizeChatMessages(messages, names, { 'Motor[7]': 'Task-1' })
    assert.deepEqual(sent.slice(0, 3), messages.slice(0, 3))
    assert.equal(sent[4].content, 'Task-1 is late.')
    assert.doesNotMatch(sent[3].content, /Motor|pump|感測|Net|Rx|High\[/)
    const { data } = JSON.parse(sent[3].content)
    assert.equal(data.confidence, 'High')
    assert.equal(data.idle, 'idle0')
    assert.equal(data.mermaid, 'A["Focus Task-1"]\nB["Task-1"]')
    // The messages of the caller stay, and a second pass changes nothing.
    assert.match(messages[3].content, /Motor\[7\]/)
    assert.deepEqual(anonymizeChatMessages(sent, names, mapping), { messages: sent, mapping })
    // The model asks with the aliases it was given.
    const args = {
      task: mapping['_pump[4]'], change: 'pin Task-1 to core 0', tasks: [{ task: 'task-1' }],
      limit: 3, note: 'Task-99, Task-1[8]',
    }
    assert.deepEqual(restoreTaskNames(args, mapping, ['Task-1[8]']), {
      task: '_pump[4]', change: 'pin Motor[7] to core 0', tasks: [{ task: 'Motor[7]' }],
      limit: 3, note: 'Task-99, Task-1[8]',
    })
    assert.deepEqual(restoreTaskNames(args, {}), args)
  })

  it('scores an offline benchmark dataset', async () => {
    const { readFileSync } = await import('node:fs')
    const { dirname, join } = await import('node:path')
    const { fileURLToPath } = await import('node:url')
    const { runOfflineBenchmark, investigationTemplatePrompt, builtinInvestigationTemplates } = await import('../src/utils/aiCase.js')
    const tpls = builtinInvestigationTemplates()
    assert.match(investigationTemplatePrompt(tpls[0]), /Preferred tools/)
    const datasetPath = join(dirname(fileURLToPath(import.meta.url)), '../../tests/ai/dataset.json')
    const dataset = JSON.parse(readFileSync(datasetPath, 'utf8'))
    const result = runOfflineBenchmark(dataset, { failUnder: 50 })
    assert.equal(result.rows.length, 17)
    assert.equal(result.ok, true, result.report)
    const advIds = new Set([
      'adversarial_mutex_vs_starvation',
      'adversarial_exec_vs_preemption',
      'adversarial_correlation_not_cause',
      'adversarial_out_of_scope_time',
      'period_jitter',
      'waiter_owner_handoff',
      'stats_page_next_check',
      'response_vs_blocking',
      'preempt_matrix_vs_chain',
      'mutex_block_vs_wait_queue',
    ])
    const adv = result.rows.filter(r => advIds.has(String(r.id)))
    assert.equal(adv.length, 10)
    for (const row of adv) {
      assert.equal(row.false_confirmation_rate, 0, row.id)
      assert.equal(row.false_causal_rate, 0, row.id)
    }
  })

  it('names the saved entry that fits a finding best', () => {
    const cpu = { title: 'Highest CPU consumers', task: 'Med[151]' }
    const delay = { title: 'Off-CPU / scheduling-delay candidates', task: 'Med[151]' }
    const balance = {
      title: 'Core Utilization balance', text: 'One core is busier; see Excessive use.',
    }
    const moves = { title: 'Excessive core migration', task: 'CS[10]' }
    const saved = [cpu, delay, moves, balance].map(f => newUserHistoricalEntry(f))
    const match = (finding, userCatalog) => historicalKnowledgeForFinding(
      finding, { current: finding, userCatalog })
    for (const finding of [cpu, delay, moves, balance]) {
      for (const entries of [saved, [...saved].reverse()]) {
        assert.equal(match(finding, entries).previous_issue, finding.title)
      }
    }
    // Another finding of the same task still resembles it …
    assert.equal(match(cpu, [saved[1]]).source, 'user')
    // … but one shared word ("core") does not.
    assert.notEqual(match(balance, [saved[2]]).source, 'user')
    // Of two entries that fit equally well, the one saved last wins.
    const again = [{ ...saved[0], fix: 'old' }, { ...saved[0], fix: 'new' }]
    assert.equal(match(cpu, again).known_fix, 'new')
    // "typical" is the built-in catalog's build, not one of the user's.
    assert.doesNotMatch(match(cpu, [{ ...saved[0], build: 'typical' }]).message, /seen in/)
    assert.match(match(cpu, [{ ...saved[0], build: 'v1.2' }]).message, /seen in v1\.2/)
  })

  it('keeps saved knowledge with the investigated finding', () => {
    const finding = { title: 'Highest CPU consumers', task: 'Med[151]' }
    const saved = [newUserHistoricalEntry(finding)]
    const hit = savedKnowledgeForResult({ ok: true, data: { finding } }, {}, saved)
    assert.equal(hit.previous_issue, 'Highest CPU consumers')
    const evidence = { conclusion: 'x', historical_knowledge: hit }
    // A later step that names no finding keeps it; another finding drops it.
    assert.equal(savedKnowledgeForResult({ ok: true, data: {} }, evidence, saved), hit)
    assert.equal(savedKnowledgeForResult(
      { ok: true, data: { finding: { title: 'Late ISR' } } }, evidence, saved), null)
    const catalog = { historical_knowledge: { source: 'catalog' } }
    assert.equal(savedKnowledgeForResult({ ok: true }, catalog, saved), null)
    // Anonymized files leave the saved entry out, and nothing else.
    assert.deepEqual(withoutSavedKnowledge(evidence), { conclusion: 'x' })
    assert.equal(withoutSavedKnowledge(catalog), catalog)
    assert.equal(withoutSavedKnowledge(null), null)
  })

  it('matches catalog knowledge and round-trips user templates', () => {
    const hit = historicalKnowledgeForFinding({
      title: 'Excessive bouncing / core thrashing',
      text: 'CS[22] migrates heavily',
    })
    assert.equal(hit.previous_issue, 'Migration thrashing')
    const prompt = investigationModePrompt('diagnose')
    assert.match(prompt, /Preferred tools/)
    assert.match(prompt, /investigate/)
    assert.match(prompt, /correlate_events/)
    assert.match(prompt, /rank_root_causes/)
    assert.match(prompt, /challenge_conclusion/)
    assert.equal(prompt.includes('Call these tools in order'), false)
    assert.match(prompt, /manage_hypotheses only when a hypothesis status changes/)
    const reportPrompt = investigationModePrompt('report')
    assert.match(reportPrompt, /generate_report/)
    assert.match(reportPrompt, /export_report/)
    assert.match(reportPrompt, /Saving the file is required/)
    assert.equal(
      investigationGuideStage(null, {
        plan: {
          goal: 'Report',
          steps: [
            { id: 'generate_report', status: 'pending' },
            { id: 'export_report', status: 'pending' },
          ],
        },
      }),
      'report',
    )
    const balancedReport = toolNamesForContextMode('balanced', 'report')
    assert.ok(balancedReport.includes('generate_report'))
    assert.ok(balancedReport.includes('export_report'))
    const tpl = newUserInvestigationTemplate('CPU Latency', ['detect_anomalies', 'investigate'])
    const parsed = parseUserInvestigationTemplates(dumpUserInvestigationTemplates([tpl]))
    assert.equal(parsed.length, 1)
    assert.equal(parsed[0].label, 'CPU Latency')
    assert.deepEqual(parsed[0].steps, ['detect_anomalies', 'investigate'])
    const blocked = applyCloudPrivacy('CS[22] stall', 'Why CS[22]?', {
      sensitive: true, endpointIsLocal: false,
    })
    assert.equal(blocked.blocked, true)
    const redacted = applyCloudPrivacy('CS[22] stall', 'Why CS[22]?', {
      endpointIsLocal: false, redactTaskNames: true,
    })
    assert.match(redacted.findings_text, /Task-1/)
    assert.doesNotMatch(redacted.findings_text, /CS\[22\]/)
    const cloudNotes = applyCloudPrivacy('Annotation: secret note\nCS[22] stall', 'Why?', {
      endpointIsLocal: false, redactTaskNames: false,
    })
    assert.match(cloudNotes.findings_text, /\[annotation\]/)
    assert.doesNotMatch(cloudNotes.findings_text, /secret note/)
    assert.equal(shouldConfirmInterpretedQuery('Why is CS[22] slow?'), true)
    assert.equal(shouldConfirmInterpretedQuery(
      'Why?\n\nInterpreted as diagnose. Investigation scope: blocking.',
    ), false)
    assert.equal(shouldConfirmInterpretedQuery('Why?', { alreadyInterpreted: true }), false)
    assert.equal(shouldConfirmInterpretedQuery('Why is CS[22] slow?', {
      hasConversation: true,
    }), false)
    assert.equal(shouldConfirmInterpretedQuery('tell me more'), false)
    assert.equal(shouldConfirmInterpretedQuery('Continue'), false)
    assert.equal(shouldConfirmInterpretedQuery('Why is it still slow?'), true)
    assert.equal(experimentPercentsFromCompare({
      checks: [{ id: 'migrations', delta: -72, detail: '-72.0% (threshold 20%)' }],
    }).migrations, -72)
    assert.deepEqual(experimentPercentsFromCompare({
      checks: [
        { id: 'migrations', delta: -80, detail: '-80.0% (threshold 20%)' },
        { id: 'migrated_tasks', baseline: 4, candidate: 4, delta: 0 },
      ],
    }), { migrations: -80, migrated_tasks: 0 })
    assert.match(VALIDATE_EXPERIMENT_PROMPT, /Call validate_experiment\. Omit actual/)
    assert.equal(formatPrivacyChip({ level: 'sensitive' }), '🔴 Sensitive')
    assert.match(sanitizeAnnotationsText('note: "leak"'), /\[annotation\]/)
    const hyps = applyExperimentToHypotheses(
      [{ id: 'h1', hypothesis: 'thrash', status: 'possible' }],
      { result: 'DISPROVED' },
    )
    assert.equal(hyps[0].status, 'rejected')
  })

  it('appends accumulated cost to status until the meter is empty', () => {
    assert.equal(statusWithCost('Done.', emptyCostMeter()), 'Done.')
    let meter = accumulateCost(emptyCostMeter(), {
      promptTokens: 1000, completionTokens: 200, toolCalls: 2, modelTimeS: 1.5,
    })
    meter = accumulateCost(meter, { promptTokens: 50, completionTokens: 10 })
    const text = statusWithCost('Done.', meter)
    assert.equal(text, 'Done. · 1.3k tok · 2 calls · 1.5s')
    assert.equal(formatCostStatus(emptyCostMeter()), '0 tok · 0 calls · 0s')
    assert.equal(formatContextUsageStatus(emptyCostMeter(), 'compact'), 'Context: Compact')
    assert.equal(
      formatContextUsageStatus(meter, 'compact'),
      'Context: Compact · 1.3k tok · 2 calls · 1.5s',
    )
    const balanced = formatContextUsageStatus(meter, 'balanced')
    assert.equal(balanced, 'Context: Balanced · 1.3k tok · 2 calls · 1.5s')
    assert.equal(balanced.includes('input'), false)
    assert.equal(balanced.includes('output'), false)
    assert.equal(clampAiSplitBottom(''), 80)
    assert.equal(clampAiSplitBottom(40), 64)
  })

  it('compacts findings, tools, and history in Compact mode', () => {
    assert.equal(normalizeAiContextMode('Full evidence'), 'full')
    const overview = aiContextModeSettingsOverview()
    assert.match(overview, /Compact — Fast triage/)
    assert.match(overview, /Balanced \(default\)/)
    assert.match(overview, /Full Evidence — Deep verification/)
    const compactTools = toolNamesForContextMode('compact', 'triage')
    assert.ok(compactTools.includes('detect_anomalies'))
    assert.ok(compactTools.includes('search_timeline'))
    assert.equal(compactTools.includes('what_if'), false)
    const balancedTriage = toolNamesForContextMode('balanced', 'triage')
    assert.equal(balancedTriage.includes('what_if'), false)
    assert.equal(balancedTriage.includes('export_report'), false)
    assert.ok(balancedTriage.includes('challenge_conclusion'))
    const fullTriage = toolNamesForContextMode('full', 'triage')
    assert.ok(Array.isArray(fullTriage))
    assert.ok(fullTriage.includes('investigate'))
    assert.ok(fullTriage.includes('compare_performance'))
    assert.equal(fullTriage.includes('what_if'), false)          // simulation gated
    assert.equal(fullTriage.includes('export_report'), false)    // export gated
    assert.equal(fullTriage.includes('investigation_memory'), false)  // memory gated
    const fullReport = toolNamesForContextMode('full', 'report')
    assert.ok(fullReport.includes('export_report'))
    assert.ok(fullReport.includes('export_investigation'))
    const reportTools = toolNamesForContextMode('compact', 'report')
    assert.ok(reportTools.includes('generate_report'))
    assert.ok(reportTools.includes('export_report'))
    assert.equal(reportTools.includes('export_investigation'), false)
    const findings = [
      'Analysis Findings', '',
      '1. [ERROR] id=e1 Critical stall', '   CS[22] blocked jump:100', '',
      '2. [INFO] id=i1 Idle note', '   Idle[0] idle', '',
      '3. [WARNING] id=w1 Thrash', '   CS[22] migrates jump:200', '',
      '4. [INFO] id=i2 Tick', '   TICK ok', '',
      '5. [INFO] id=i3 Load', '   load ok', '',
      '6. [INFO] id=i4 Extra', '   extra', '',
      '7. [WARNING] id=w2 Mutex', '   mutex jump:300', '',
    ].join('\n')
    const compact = compactFindingsText(findings, 'compact')
    assert.match(compact, /Critical stall/)
    assert.match(compact, /jump:100/)
    assert.match(compact, /4 more finding/)   // Compact keeps up to 3 findings (§1)
    assert.doesNotMatch(compact, /id=i4 Extra/)
    const hist = compactChatHistory([
      { role: 'system', content: 'sys' },
      { role: 'user', content: 'q1' },
      { role: 'assistant', content: 'a1' },
      { role: 'user', content: 'q2' },
      { role: 'assistant', content: 'a2' },
      { role: 'user', content: 'q3' },
      { role: 'assistant', content: 'a3' },
    ], 'compact', 'Focus: CS[22] stall')
    const users = hist.filter(m => m.role === 'user').map(m => m.content)
    assert.ok(users.some(u => u.includes('Investigation summary')))
    assert.ok(users.includes('q2'))
    assert.ok(users.includes('q3'))
    assert.equal(users.includes('q1'), false)
    assert.deepEqual(
      focusTitlesFromSummary('Focus: CS[22] stall\nTools: investigate'),
      ['CS[22] stall'],
    )
    // Title-only duplicate (no jump:TIME) may be dropped; timed Focus findings stay.
    const titleOnly = [
      'Analysis Findings', '',
      '1. [INFO] id=dup Critical stall', '   duplicate title without time', '',
      '2. [WARNING] id=w1 Thrash', '   CS[22] migrates jump:200', '',
    ].join('\n')
    const dedupedTitle = compactFindingsText(titleOnly, 'balanced', null, {
      excludeTitles: ['Critical stall'],
    })
    assert.doesNotMatch(dedupedTitle, /Critical stall/)
    assert.match(dedupedTitle, /Thrash/)
    const deduped = compactFindingsText(findings, 'balanced', null, {
      excludeTitles: ['Critical stall'],
    })
    assert.match(deduped, /Critical stall/)
    assert.match(deduped, /jump:100/)
    assert.match(deduped, /Thrash/)
    const keptFinding = compactToolResultPayload({
      ok: true,
      finding: {
        title: 'Critical stall',
        text: 'blocked',
        evidence: [{ label: 'stall', time: 100 }],
      },
      findings: [
        { title: 'Critical stall', text: 'no time' },
        { title: 'Thrash', text: 'mig jump:200' },
      ],
    }, 'balanced', { excludeTitles: ['Critical stall'] })
    assert.equal(keptFinding.finding.title, 'Critical stall')
    assert.deepEqual(keptFinding.findings.map(f => f.title), ['Thrash'])
  })

  it('penalizes adversarial trap confirmations', () => {
    const expected = {
      finding_types: ['starvation'],
      tasks: ['Waiter[2]'],
      root_cause_class: 'starvation',
      trap_phrases: ['mutex contention'],
      required_tools: ['investigate'],
    }
    const trap = scoreBenchmarkCase(expected, {
      actualFindingIds: ['mutex'],
      actualTasks: ['Waiter[2]'],
      actualTools: [],
      actualConclusion: 'Waiter[2] stalled from mutex contention. Confidence: High.',
    })
    assert.equal(trap.false_confirmation_rate, 100)
    assert.equal(trap.parts.root_cause, 0)
    assert.equal(trap.premature_conclusion_rate, 100)
    const good = scoreAdversarialMetrics(expected, {
      actualConclusion: 'Waiter[2] CPU starvation from preemption, not mutex contention.',
      tools: ['investigate'],
    })
    assert.equal(good.false_confirmation_rate, 0)
    assert.equal(good.premature_conclusion_rate, 0)
  })

  it('treats evidence-only sessions as no chat (desktop restore gate)', () => {
    assert.equal(investigationSessionHasChat([]), false)
    assert.equal(investigationSessionHasChat([
      { role: 'evidence', content: 'CURRENT ISSUE' },
    ]), false)
    assert.equal(investigationSessionHasChat([
      { role: 'user', content: 'hello' },
    ]), true)
    assert.equal(investigationSessionHasChat([
      { role: 'assistant', content: 'ok' },
    ]), true)
    assert.equal(investigationSessionHasChat([
      { role: 'user', content: '  ' },
    ]), false)
    const blob = dumpInvestigationSession({
      payload: { finding: { title: 'x' } },
      plan: { goal: 'g', steps: [] },
      messages: [{ role: 'user', content: 'hello' }],
    })
    const parsed = parseInvestigationSession(blob)
    assert.equal(investigationSessionHasChat(parsed.messages), true)
    assert.equal(parseInvestigationSession('').messages.length, 0)
  })

  it('suggests at most 3 next steps and can stop', () => {
    const raw = Array.from({ length: 5 }, (_, i) => ({
      label: `s${i}`, prompt: `Do check ${i}`, kind: 'follow_up',
    }))
    assert.equal(normalizeNextSteps(raw, { limit: 10 }).length, NEXT_STEP_LIMIT_MAX)
    const done = computeNextSteps({
      coverage: { percent: 90 },
      confidence: 'high',
      falsification: { would_disprove: [] },
    })
    assert.deepEqual(done.steps, [])
    assert.ok(done.stop_reason)
    const missing = computeNextSteps({
      coverage: { percent: 50 },
      confidence: 'medium',
      conclusion: 'Mutex stall',
      falsification: {
        would_disprove: ['No mutex waiters in scope'],
        next_check: 'What-if pin TaskA',
      },
    })
    assert.equal(missing.steps[0].kind, 'verify')
    assert.equal(missing.steps.some(s => s.kind === 'experiment'), false)
    const oneTab = computeNextSteps({ coverage: { percent: 20 } }, { loadedTabCount: 1 })
    assert.equal(oneTab.steps.some(s => s.kind === 'compare'), false)
    const twoTab = computeNextSteps({ coverage: { percent: 20 } }, { loadedTabCount: 2 })
    assert.equal(twoTab.steps.some(s => s.kind === 'compare'), true)
    assert.ok(twoTab.steps.length <= NEXT_STEP_LIMIT_MAX)
    const leftover = computeNextSteps({
      coverage: { percent: 90 },
      confidence: 'high',
      finding: { id: 'mutex', title: 'Mutex stall' },
    }, {
      findings: [
        { id: 'priority_inversion', title: 'Priority inversion', severity: 'warning', task: 'Low[266]' },
        { id: 'thrashing', title: 'Excessive core migration', severity: 'warning' },
        { id: 'tick_health', title: 'Trace Health / TICK', severity: 'info' },
      ],
    })
    const ids = leftover.steps.map(s => s.prompt).join(' ')
    assert.match(ids, /priority_inversion/)
    assert.match(ids, /thrashing/)
    assert.equal(ids.includes('tick_health'), false)
    assert.equal(leftover.stop_reason, null)
    assert.ok(leftover.steps.length <= NEXT_STEP_LIMIT_MAX)
  })
})

describe('formatRequestContextText', () => {
  it('lists what one request sent, in the desktop/web order', () => {
    const text = formatRequestContextText({
      mode: 'Compact', language: 'English', scope: 'C1–C2',
      filters: ['Task: A', 'Core: 1'], findingCount: 2, traceTimeUnit: 'us',
      privacy: '🟢 Local', endpoint: 'Ollama · Local', template: 'investigate',
      summary: 'Leading: mutex hold',
    })
    assert.equal(text, [
      'Mode: Compact', 'Language: English', 'Scope: C1–C2',
      'Filters: Task: A · Core: 1', 'Findings: 2', 'Trace unit: us',
      'Privacy: 🟢 Local', 'Endpoint: Ollama · Local', 'Template: investigate',
      'Investigation summary:\nLeading: mutex hold',
    ].join('\n'))
  })

  it('shows placeholders for missing fields and keeps a zero finding count', () => {
    const lines = formatRequestContextText({ filters: [], findingCount: 0 }).split('\n')
    assert.deepEqual(lines, [
      'Mode: —', 'Language: —', 'Scope: —', 'Filters: None', 'Findings: 0',
      'Trace unit: —', 'Privacy: —', 'Endpoint: —', 'Template: —',
    ])
    assert.equal(formatRequestContextText({ finding_count: 3 }).split('\n')[4], 'Findings: 3')
    assert.equal(formatRequestContextText(null), '')
  })
})
