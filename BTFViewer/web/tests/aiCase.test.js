import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  accumulateCost,
  applyCloudPrivacy,
  applyExperimentToHypotheses,
  experimentPercentsFromCompare,
  formatPrivacyChip,
  formatRequestContextText,
  sanitizeAnnotationsText,
  shouldConfirmInterpretedQuery,
  VALIDATE_EXPERIMENT_PROMPT,
  buildInvestigationCase,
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
} from '../src/utils/aiCase.js'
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
