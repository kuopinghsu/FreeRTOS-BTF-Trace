import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  buildInvestigateContext,
  buildRootCauseChain,
  buildCriticalPath,
  computeEvidenceScore,
  enrichFindingsWithIds,
  evidenceScoreBar,
  extractEvidencePanelPayload,
  formatEvidencePanelMarkdown,
  formatSnsFallbackReply,
  ensureNextstepLines,
  evidencePanelSummaryLine,
  evidencePanelToggleLabel,
  investigationTreeMermaid,
  linkifyNextCheckLines,
  mergeEvidencePanelPayload,
  refreshEvidencePanelScores,
  refreshEvidencePanelNextSteps,
  formatToolUsageFold,
  evidencePanelLabels,
  conclusionStatusFromPayload,
} from '../src/utils/aiInvestigation.js'

// Tool Usage fold — mirrors _format_tool_usage_fold in
// btf_viewer_pkg/ai_investigation.py for Desktop/Web parity.
describe('formatToolUsageFold', () => {
  const L = evidencePanelLabels('English')
  const usage = { calls: [
    { name: 'query_raw_metric', category: 'Evidence', ok: true, trace_query: true, brief: 'Found off_cpu[267] Max = 34.924 ms' },
    { name: 'query_raw_metric', category: 'Evidence', ok: true, trace_query: true, brief: '' },
    { name: 'query_raw_metric', category: 'Evidence', ok: false, trace_query: true, brief: '' },
    { name: 'correlate_events', category: 'Analysis', ok: true, trace_query: false, brief: '' },
    { name: 'verify_claim', category: 'Verification', ok: true, trace_query: false, brief: 'Inconclusive — mutex ownership not established' },
    { name: 'set_cursors', category: 'Viewer', ok: true, trace_query: false, brief: '' },
  ] }

  it('returns [] when no tools ran', () => {
    assert.deepEqual(formatToolUsageFold({ calls: [] }, L), [])
    assert.deepEqual(formatToolUsageFold(null, L), [])
  })

  it('summary line distinguishes calls from unique tools and shows failures', () => {
    const md = formatToolUsageFold(usage, L).join('\n')
    assert.match(md, /<summary>Tool Usage · 6 calls \/ 4 tools · ✓ 5 · ✗ 1<\/summary>/)
    assert.match(md, /Evidence 3 · Analysis 1 · Verification 1 · Viewer 1/)
    assert.match(md, /Trace queries 3/)
  })

  it('groups repeated calls with ×N and a per-tool brief, keeps a Raw calls sub-fold', () => {
    const md = formatToolUsageFold(usage, L).join('\n')
    assert.match(md, /\*\*Evidence\*\*\n- query_raw_metric ×3 \(1 ✗\)\n  Found off_cpu\[267\] Max = 34\.924 ms/)
    assert.match(md, /\*\*Verification\*\*\n- verify_claim\n  Inconclusive — mutex ownership not established/)
    assert.match(md, /<summary>Raw calls · 6<\/summary>/)
  })

  it('omits the Raw calls sub-fold when there are no repeats', () => {
    const md = formatToolUsageFold({ calls: [
      { name: 'query_raw_metric', category: 'Evidence', ok: true, trace_query: true, brief: '' },
      { name: 'verify_claim', category: 'Verification', ok: true, trace_query: false, brief: '' },
    ] }, L).join('\n')
    assert.doesNotMatch(md, /Raw calls/)
  })
})

// Structured verification is authoritative over prose.
describe('inconclusive verify_claim can never read as Confirmed', () => {
  const strongPrior = {
    conclusion: 'Mutex CS[12] holds Worker[3] off-CPU',
    confidence: 'High',
    evidence: [
      { label: 'off-CPU episode', time: 3088582, start: 3088582, stop: 3089261, task: 'Worker[3]' },
    ],
    evidence_quality: { band: 'strong', bar: 'strong', flags: { direct_evidence: true } },
  }

  it('folds an inconclusive verdict into payload.validation', () => {
    const payload = extractEvidencePanelPayload('verify_claim', {
      ok: true,
      data: { verdict: 'inconclusive', reason: 'mutex ownership was not established' },
    })
    assert.ok(payload)
    assert.equal(payload.validation.ok, false)
    assert.equal(payload.validation.issues[0].kind, 'verification')
  })

  it('downgrades the merged verdict away from Confirmed', () => {
    const merged = mergeEvidencePanelPayload(strongPrior, extractEvidencePanelPayload('verify_claim', {
      ok: true,
      data: { verdict: 'inconclusive', reason: 'mutex ownership was not established' },
    }))
    const md = formatEvidencePanelMarkdown(merged, 'English')
    const verdict = evidencePanelSummaryLine(md)
    assert.doesNotMatch(verdict, /Confirmed/)
    assert.match(verdict, /Suspected|Correlated/)
  })

  it('gates both confirmed paths of conclusionStatusFromPayload on validation.ok', () => {
    const strongBand = {
      conclusion: 'x',
      confidence: 'High',
      evidence: [{ label: 'e', time: 1 }],
      evidence_quality: { band: 'strong', flags: { direct_evidence: true } },
    }
    // Genuine confirmed: no negative verification.
    assert.equal(conclusionStatusFromPayload(strongBand), 'confirmed')
    // band==='strong' path is gated.
    assert.equal(
      conclusionStatusFromPayload({ ...strongBand, validation: { ok: false } }),
      'suspected',
    )
    // conf==='high' + empty band path is gated too.
    const highConf = {
      conclusion: 'x',
      confidence: 'High',
      evidence: [{ label: 'e', time: 1 }],
      evidence_quality: { band: '' },
    }
    assert.equal(
      conclusionStatusFromPayload({ ...highConf, validation: { ok: false } }),
      'correlated',
    )
  })
})

// Phase 4: investigation tree mermaid — mirrors
// tests/test_ai_investigation.py (Python) for Desktop/Web parity.
describe('investigationTreeMermaid', () => {
  it('returns empty string with no chain and no hypotheses', () => {
    assert.equal(investigationTreeMermaid([], []), '')
    assert.equal(investigationTreeMermaid(undefined, undefined), '')
  })

  it('renders chain steps and hypotheses anchored to the first step', () => {
    const finding = {
      id: 'thrashing',
      severity: 'warning',
      title: 'Excessive bouncing / core thrashing',
      text: 'CS[28] migrates heavily',
    }
    const chain = buildRootCauseChain(finding)
    assert.ok(chain.length)
    const hyps = [
      { hypothesis: 'Core thrashing / lock bounce', why: 'High migration' },
      { hypothesis: 'Missing affinity pin', why: 'Equal-priority fan-out' },
    ]
    const src = investigationTreeMermaid(chain, hyps)
    assert.match(src, /^graph TD/)
    assert.equal((src.match(/S0\[/g) || []).length, 1)
    assert.match(src, /S0 --> S1/)
    assert.match(src, /H0\(Core thrashing/)
    assert.match(src, /S0 --> H0/)
    assert.match(src, /H1\(Missing affinity pin\)/)
    assert.doesNotMatch(src, /\[28\]/)
  })

  it('sanitizes mermaid delimiter characters out of labels', () => {
    const chain = [{ label: 'Weird [brackets] (parens) "quotes" | pipe', kind: 'finding' }]
    const src = investigationTreeMermaid(chain, [])
    assert.doesNotMatch(src, /\[brackets\]/)
    assert.doesNotMatch(src, /\(parens\)/)
    assert.doesNotMatch(src, /"/)
    assert.doesNotMatch(src, /\|/)
  })

  it('is wired into buildInvestigateContext / extractEvidencePanelPayload', () => {
    const findings = enrichFindingsWithIds([
      {
        id: 'thrashing',
        severity: 'warning',
        title: 'Excessive bouncing / core thrashing',
        text: 'CS[28] migrates heavily',
      },
    ])
    const ctx = buildInvestigateContext(findings, 'thrashing', { depth: 2 })
    const payload = extractEvidencePanelPayload('investigate', { ok: true, data: ctx })
    assert.ok(payload)
    assert.ok('root_cause_chain' in payload)
    assert.ok('hypotheses' in payload)
    const src = investigationTreeMermaid(payload.root_cause_chain, payload.hypotheses)
    assert.match(src, /^graph TD/)
  })
})

// Phase 4: AI Evidence Score heuristic — mirrors
// tests/test_ai_investigation.py (Python) for Desktop/Web parity.
describe('evidenceScoreBar', () => {
  it('formats a text meter clamped to [0, 100]', () => {
    assert.equal(evidenceScoreBar(0), `${'░'.repeat(10)} 0%`)
    assert.equal(evidenceScoreBar(100), `${'█'.repeat(10)} 100%`)
    assert.equal(evidenceScoreBar(80), `${'█'.repeat(8)}${'░'.repeat(2)} 80%`)
    assert.equal(evidenceScoreBar(-20), `${'░'.repeat(10)} 0%`)
    assert.equal(evidenceScoreBar(250), `${'█'.repeat(10)} 100%`)
  })
})

describe('computeEvidenceScore', () => {
  it('sums direct evidence, timeline, and metric correlation bonuses', () => {
    const result = computeEvidenceScore([
      { label: 'blocking: mutex wait', time: 1000 },
      { label: 'sync: mutex take', time: 1200 },
    ], {
      alternatives: [{ status: 'plausible' }],
      evidenceChain: '### Evidence chain',
      checks: [{ label: 'Migrations', status: 'fail' }],
    })
    assert.equal(result.score, 80)
    assert.equal(result.label, 'AI Evidence Score — heuristic')
    assert.equal(result.breakdown.length, 3)
    assert.match(result.bar, /80%/)
  })

  it('penalizes untested alternatives and missing evidence', () => {
    const result = computeEvidenceScore([], {
      alternatives: [
        { status: 'plausible' },
        { status: 'untested' },
        { status: 'untested' },
        { status: 'untested' },
      ],
    })
    // -10 (missing evidence) and -15 (capped at 3x -5 for untested alts).
    assert.equal(result.score, 0)
    const labels = result.breakdown.map(b => b.label)
    assert.ok(labels.some(l => l.includes('untested')))
    assert.ok(labels.some(l => l.includes('Missing direct evidence')))
  })

  it('scores partial evidence without timeline/metric correlation bonus', () => {
    const result = computeEvidenceScore([{ label: 'evidence', time: 500 }], {
      alternatives: [{ status: 'untested' }],
    })
    // +40 (has times) - 5 (one untested alternative) = 35.
    assert.equal(result.score, 35)
  })

  it('treats need_evidence aliases as untested and keeps chain +25', () => {
    for (const status of ['need_evidence', 'needs_evidence', '']) {
      const result = computeEvidenceScore(
        [{ label: 'blocking: wait', time: 100 }],
        { alternatives: [{ status }], evidenceChain: 'Finding → blocking' },
      )
      assert.equal(result.score, 60, status)
    }
  })

  it('keeps evidence_chain when timed evidence rows exist', () => {
    const payload = extractEvidencePanelPayload('investigate', {
      ok: true,
      finding: {
        title: 'Stall',
        text: 'blocked',
        evidence: [{ label: 'blocking: wait', time: 100 }],
      },
      evidence_chain: 'Finding → blocking',
      alternatives: [],
    })
    assert.equal((payload.evidence || []).length, 1)
    assert.match(String(payload.evidence_chain || ''), /Finding → blocking/)
  })

  it('promotes jump:TIME from finding text into investigate evidence', () => {
    const findings = enrichFindingsWithIds([{
      id: 'thrash',
      severity: 'warning',
      title: 'Excessive bouncing / core thrashing',
      text: 'CS[22] migrates heavily jump:2500',
    }])
    const ctx = buildInvestigateContext(findings, 'thrash')
    assert.ok((ctx.evidence_score || 0) >= 60)
    assert.ok(['medium', 'medium-high', 'strong'].includes(ctx.evidence_quality?.band))
    assert.ok((ctx.finding?.evidence || []).some(e => e.time === 2500))
  })

  it('feeds search_timeline hits into the evidence panel', () => {
    const payload = extractEvidencePanelPayload('search_timeline', {
      ok: true,
      message: '3 match(es)',
      times: [100, 200, 300],
      count: 3,
      mode: 'contains',
      query: 'CS[22]',
    })
    assert.equal((payload.evidence || []).length, 3)
    assert.ok((payload.evidence_score || 0) >= 40)
  })

  it('is wired into buildInvestigateContext', () => {
    const findings = enrichFindingsWithIds([
      {
        id: 'thrashing',
        severity: 'warning',
        title: 'Excessive bouncing / core thrashing',
        text: 'CS[28] migrates heavily',
      },
    ])
    const ctx = buildInvestigateContext(findings, 'thrashing', { depth: 2 })
    assert.ok('evidence_score' in ctx)
    assert.ok('evidence_score_breakdown' in ctx)
    assert.ok(Number.isInteger(ctx.evidence_score))
    assert.ok(ctx.evidence_score >= 0)
    assert.ok(ctx.evidence_score <= 100)
  })

  it('is wired into extractEvidencePanelPayload', () => {
    const result = {
      ok: true,
      data: {
        task: 'CS[28]',
        events: [
          { time: 100, kind: 'blocking', detail: 'wait' },
          { time: 200, kind: 'sync', detail: 'mutex take' },
        ],
        correlation: 0.8,
      },
    }
    const payload = extractEvidencePanelPayload('correlate_events', result)
    assert.ok(payload)
    assert.ok('evidence_score' in payload)
    assert.ok('evidence_score_bar' in payload)
    assert.ok(payload.evidence_score >= 40 + 25)
    assert.ok((payload.falsify || {}).supporting?.length)
    const interpreted = extractEvidencePanelPayload('interpret_query', {
      ok: true,
      data: {
        interpreted_question: 'Why is TaskA slow?',
        mode: 'diagnose',
        scope: ['execution', 'blocking'],
      },
    })
    assert.equal(interpreted.investigation_case?.conclusion, 'Why is TaskA slow?')
  })

  it('orders the critical path by time when no timestamp is given, as the desktop apps do', () => {
    const { path } = buildCriticalPath([
      { time: 10, kind: 'execution' },
      { time: 20, kind: 'blocking' },
      { time: 30, kind: 'execution' },
      { time: 40, kind: 'execution' },
      { time: 40, kind: 'blocking' },
    ])
    assert.deepEqual(path.map(s => s.time), [10, 20, 30, 40, 40])
    assert.match(path[3].detail, /^Blocked/)
  })

  it('keeps find_critical_path mermaid in the Evidence panel payload', () => {
    const path = buildCriticalPath([
      { time: 1000, kind: 'blocking', detail: 'Low[266] wait' },
      { time: 1200, kind: 'execution', detail: 'on CPU' },
      { time: 1400, kind: 'migration', detail: 'Core_0 -> Core_1' },
    ], { task: 'Low[266]', timestamp: 1200 })
    assert.equal(path.ok, true)
    assert.match(path.mermaid, /^graph LR/)
    assert.doesNotMatch(path.mermaid, /\[266\]/)
    const payload = extractEvidencePanelPayload('find_critical_path', {
      ok: true,
      message: path.message,
      data: path,
    })
    assert.ok(payload)
    assert.match(String(payload.conclusion || ''), /^Critical path/)
    assert.match(String(payload.graph_mermaid || ''), /graph LR/)
    const md = formatEvidencePanelMarkdown(payload, 'English')
    assert.match(md, /Critical path/)
    assert.match(md, /```mermaid/)
    const mermaidAt = md.indexOf('```mermaid')
    const detailsAt = md.indexOf('Investigation details')
    assert.ok(mermaidAt >= 0)
    assert.ok(detailsAt < 0 || mermaidAt < detailsAt)
    const wrap = formatSnsFallbackReply(payload)
    assert.match(wrap, /Critical path/)
    assert.match(wrap, /jump:/)
    const zhWrap = formatSnsFallbackReply(payload, 'Traditional Chinese (繁體中文)')
    assert.match(zhWrap, /關鍵路徑/)
    assert.match(zhWrap, /Low\[266\]/)
    assert.match(
      formatSnsFallbackReply({}, 'Traditional Chinese (繁體中文)'),
      /證據與驗證/,
    )
  })

  it('preserves task, core, and duration on evidence rows', () => {
    const corr = extractEvidencePanelPayload('correlate_events', {
      ok: true,
      data: {
        task: 'Worker[3]',
        events: [
          {
            time: 1000, kind: 'execution', detail: 'dur=500 core=Core_2',
            task: 'Worker[3]', core: 'Core_2',
            start: 1000, stop: 1500, duration: 500,
          },
          { time: 2000, kind: 'blocking', detail: '800', duration: 800 },
        ],
      },
    })
    assert.equal(corr.evidence[0].task, 'Worker[3]')
    assert.equal(corr.evidence[0].core, 'Core_2')
    assert.equal(corr.evidence[0].start, 1000)
    assert.equal(corr.evidence[0].stop, 1500)
    assert.equal(corr.evidence[1].task, 'Worker[3]')
    assert.equal(corr.evidence[1].start, 2000)
    assert.equal(corr.evidence[1].stop, 2800)
    const md = formatEvidencePanelMarkdown(corr, 'English')
    assert.match(md, /Worker\[3\]/)
    assert.match(md, /Core_2/)
    assert.doesNotMatch(md, /\| Worker\[3\] \| — \| — \|/)

    const inv = extractEvidencePanelPayload('investigate', {
      ok: true,
      data: {
        finding: {
          title: 'Stall',
          text: 'Worker[3] stalled',
          task: 'Worker[3]',
          evidence: [{ label: 'finding text', time: 42 }],
        },
      },
    })
    assert.equal(inv.evidence[0].task, 'Worker[3]')
  })

  it('expands Investigation details and collapses one-level evidence folds', () => {
    const timeline = formatEvidencePanelMarkdown({
      conclusion: 'Hits near CS[20]',
      confidence: 'medium',
      coverage: { percent: 20, bar: '██░░░░ 20%' },
      evidence_quality: { band: 'weak', bar: 'weak' },
      evidence: [
        { label: 'timeline hit', time: 1017439 },
        { label: 'timeline hit', time: 1018601 },
        { label: 'timeline hit', time: 1020000 },
      ],
      graph_mermaid: 'graph LR\nA-->B',
      falsify: {
        next_check: 'Inspect Mutex Blocking for CS[20].',
        would_disprove: ['No mutex waiters in scope'],
      },
      confidence_evolution: 'Start → medium',
      tool_reasons: [{ tool: 'search_timeline', reason: 'locate hits' }],
    }, 'English')
    assert.match(timeline, /ai-ev-fold/)
    assert.match(timeline, /<summary>Timeline evidence · 3<\/summary>/)
    assert.match(timeline, /<details class="ai-ev-fold ai-ev-fold-l1" open>\s*<summary>Investigation details<\/summary>/)
    assert.match(timeline, /<details class="ai-ev-fold ai-ev-fold-l1">\s*<summary>Timeline evidence · 3<\/summary>/)
    assert.match(timeline, /<details class="ai-ev-fold ai-ev-fold-l1">\s*<summary>Evidence graph<\/summary>/)
    assert.match(timeline, /<details class="ai-ev-fold ai-ev-fold-l2">\s*<summary>Confidence evolution<\/summary>/)
    assert.match(timeline, /\*\*▶ Recommended next check:\*\*/)
    assert.match(timeline, /\*\*Missing evidence\*\*/)
    assert.doesNotMatch(timeline, /\| Task \|/)
    assert.doesNotMatch(timeline, /\| Core \|/)
    assert.doesNotMatch(timeline, /\*\*▸ Investigation details\*\*/)
  })

  it('localizes Investigation details and Tool Usage for Traditional Chinese', () => {
    const md = formatEvidencePanelMarkdown({
      conclusion: '相關事件',
      confidence: 'medium',
      evidence_quality: { band: 'weak', bar: 'weak' },
      confidence_evolution: 'Start → medium',
      tool_usage: { calls: [
        { name: 'search_timeline', category: 'Evidence', ok: true, trace_query: true, brief: '' },
      ] },
    }, 'Traditional Chinese (繁體中文)')
    assert.match(md, /<summary>調查詳情<\/summary>/)
    assert.doesNotMatch(md, /Investigation details/)
    assert.match(md, /<summary>工具使用 · 1 次呼叫 \/ 1 種工具 · ✓ 1<\/summary>/)
    assert.match(md, /追蹤查詢 1/)
    assert.match(md, /search_timeline/)
    assert.doesNotMatch(md, /Why\?/)
    assert.doesNotMatch(md, /btftool:why/)
  })

  it('summarizes Evidence & Validation verdict line for panel header', () => {
    const md = formatEvidencePanelMarkdown({
      conclusion: '相關事件',
      confidence: 'medium',
    }, 'Traditional Chinese (繁體中文)')
    const summary = evidencePanelSummaryLine(md)
    assert.match(summary, /Verdict:/)
    assert.doesNotMatch(summary, /\*\*/)
  })

  it('localizes expand/collapse all labels', () => {
    assert.equal(
      evidencePanelToggleLabel(false, 'Traditional Chinese (繁體中文)'),
      '全部展開',
    )
    assert.equal(
      evidencePanelToggleLabel(true, 'Traditional Chinese (繁體中文)'),
      '全部摺疊',
    )
  })

  it('extracts explain_finding / interpret_query / validate_experiment / manage_hypotheses', () => {
    const explained = extractEvidencePanelPayload('explain_finding', {
      ok: true,
      data: {
        finding: { title: 'Migration thrash', text: 'CS[22] bounce' },
        hypotheses: [{ hypothesis: 'Thrash', status: 'possible' }],
        explanation: 'Task CS[22] is bouncing.',
      },
    })
    assert.ok(explained)
    assert.match(explained.conclusion, /Migration thrash/)
    const interpreted = extractEvidencePanelPayload('interpret_query', {
      ok: true,
      data: {
        interpreted_question: 'Why is TaskA slow?',
        mode: 'diagnose',
        scope: ['execution', 'blocking'],
      },
    })
    assert.ok(interpreted)
    assert.equal(interpreted.conclusion, 'Why is TaskA slow?')
    assert.match(String(interpreted.subtitle || ''), /diagnose/)
    const validated = extractEvidencePanelPayload('validate_experiment', {
      ok: true,
      data: {
        result: 'VALIDATED',
        rows: [
          { metric: 'migrations', expected: -50, actual: -72, status: 'validated' },
        ],
      },
    })
    assert.ok(validated)
    assert.equal(validated.conclusion, 'VALIDATED')
    assert.equal(validated.checks[0].label, 'migrations')
    const managed = extractEvidencePanelPayload('manage_hypotheses', {
      ok: true,
      data: {
        finding: { title: 'Mutex contention' },
        hypotheses: [{ hypothesis: 'Lock hold', status: 'supported' }],
      },
    })
    assert.ok(managed)
    assert.equal(managed.conclusion, 'Mutex contention')
    const planned = extractEvidencePanelPayload('plan_investigation', {
      ok: true,
      message: 'Plan with 2 hypotheses, 4 steps',
      data: { steps: ['detect_contradictions'] },
    })
    assert.ok(planned)
    assert.match(planned.conclusion, /Plan with/)
  })
})

describe('mergeEvidencePanelPayload', () => {
  it('keeps timed evidence when late planner tools score 0', () => {
    const strong = extractEvidencePanelPayload('correlate_events', {
      ok: true,
      data: {
        task: 'CS[22]',
        events: [
          { kind: 'migration', detail: 'c0->c1', time: 1487000 },
          { kind: 'ready', detail: 'wake', time: 1487100 },
        ],
        correlation: 0.9,
      },
    })
    assert.ok(strong.evidence_score >= 40 + 25)
    const late = extractEvidencePanelPayload('challenge_conclusion', {
      ok: true,
      message: 'Challenge: conclusion holds',
      data: { verdict: 'Confirmed', confidence: 'High' },
    })
    assert.equal(late.evidence_score, 0)
    const merged = mergeEvidencePanelPayload(strong, late)
    assert.ok(merged.evidence_score >= 40 + 25)
    assert.equal(merged.conclusion, late.conclusion)
    assert.ok((merged.evidence || []).some(e => e.time != null))
    assert.equal(Number(late.coverage?.percent) || 0, 0)
    assert.ok((Number(merged.coverage?.percent) || 0) > 0)
  })

  it('keeps coverage after unverified final-reply claims', () => {
    const strong = extractEvidencePanelPayload('correlate_events', {
      ok: true,
      data: {
        task: 'CS[22]',
        events: [
          { kind: 'migration', detail: 'c0->c1', time: 1487000 },
          { kind: 'ready', detail: 'wake', time: 1487100 },
        ],
        correlation: 0.9,
      },
    })
    const refreshed = refreshEvidencePanelScores({
      ...strong,
      claims: [{ kind: 'task', value: 'InventedTask', ok: false }],
      validation: { ok: false, claims: [{ kind: 'task', value: 'InventedTask', ok: false }] },
    })
    assert.ok((Number(refreshed.coverage?.percent) || 0) > 0)
  })

  it('keeps prior alternatives when late tool sends empty list', () => {
    const prev = extractEvidencePanelPayload('investigate', {
      ok: true,
      data: {
        finding: {
          title: 'Stall',
          evidence: [{ label: 'blocking: wait', time: 100 }],
        },
        alternatives: [{ status: 'need_evidence', hypothesis: 'alt' }],
      },
    })
    const late = extractEvidencePanelPayload('challenge_conclusion', {
      ok: true,
      message: 'Challenge: conclusion holds',
      data: { verdict: 'Confirmed', confidence: 'High', alternatives: [] },
    })
    const merged = mergeEvidencePanelPayload(prev, late)
    assert.equal((merged.alternatives || []).length, 1)
  })

  it('renders Run next-step links and keeps conclusion when merging next_steps', () => {
    const md = formatEvidencePanelMarkdown({
      conclusion: 'Mutex stall',
      confidence: 'Medium',
      next_steps: [
        {
          label: 'Verify mutex contention',
          prompt: 'Verify mutex contention in the current scope.',
          reason: 'missing mutex',
          kind: 'verify',
        },
        {
          label: 'Inspect Waiter × Owner',
          prompt: 'Open Waiter × Owner for CS[20].',
          kind: 'statistics',
        },
      ],
    }, 'English')
    assert.match(md, /btfnext:run\/0/)
    assert.match(md, /\[Run\]/)
    assert.match(md, /More next steps/)
    assert.match(md, /btfnext:run\/1/)
    const done = formatEvidencePanelMarkdown({
      conclusion: 'Mutex stall',
      next_steps: [],
      stop_reason: 'Evidence is sufficient; no further check is required.',
    }, 'English')
    assert.match(done, /Investigation complete/)
    assert.doesNotMatch(done, /More next steps/)
    assert.doesNotMatch(done, /btfnext:/)
    const empty = formatEvidencePanelMarkdown({
      conclusion: 'Mutex stall',
      next_steps: [],
    }, 'English')
    assert.doesNotMatch(empty, /More next steps/)
    assert.doesNotMatch(empty, /Investigation complete/)
    const leftover = linkifyNextCheckLines(
      'Remaining Findings (Title + Next Check)\n'
      + '**Priority inversion (id=priority_inversion)**\n'
      + 'Title: Priority inversion (L/M/H) suspected for Low[266] and PS[228].\n'
      + 'Next check: Inspect Priority Inheritance boost episodes.\n',
      [{
        label: 'Priority inversion',
        prompt: 'Investigate remaining finding Priority inversion (id=priority_inversion).',
        kind: 'investigate',
      }],
      [{ id: 'priority_inversion', title: 'Priority inversion' }],
    )
    assert.doesNotMatch(leftover, /btfnext:/)
    assert.doesNotMatch(leftover, /\[Run\]/)
    assert.match(leftover, /Next check: Inspect Priority Inheritance boost episodes\./)
    const heading = linkifyNextCheckLines(
      'Next Check\n'
      + 'Investigate Core-Pair Migration Summary to determine if the '
      + 'high frequency of Med[267] interruptions correlates with '
      + 'specific migrations of CS tasks between cores.\n'
      + 'Viewer Action: focus_evidence applied '
      + '(Cursors set to jump:3086233–jump:3134897, Task Med[267] highlighted).\n',
      [{
        label: 'Inspect core-pair migrations',
        prompt: 'Inspect Core-Pair Migration Summary in the current scope.',
        kind: 'statistics',
      }],
    )
    assert.doesNotMatch(heading, /btfnext:/)
    assert.doesNotMatch(heading, /\[Run\]/)
    assert.match(heading, /Viewer Action: focus_evidence applied/)
    const taggedFindings = []
    const remaining = linkifyNextCheckLines(
      'Remaining Findings\n'
      + '**Priority inversion (id=priority_inversion)**\n'
      + 'Title: Priority inversion (L/M/H) suspected for Low[266] and PS[228].\n'
      + 'nextstep:{Inspect Priority Inheritance boost episodes.}\n',
      null,
      [{ id: 'priority_inversion', title: 'Priority inversion' }],
      taggedFindings,
    )
    assert.deepEqual(taggedFindings, ['Inspect Priority Inheritance boost episodes.'])
    assert.match(remaining, /btfnext:text\/0/)
    assert.match(remaining, /btfstats:section\/priority/)
    assert.doesNotMatch(remaining, /btfnext:run/)
    assert.doesNotMatch(remaining, /nextstep:/)
    const zhAction = (
      '建議將 CS[20] 任務固定 (pin) 至單一核心 (設定 CPU Affinity)，'
      + '以消除頻繁的上下文切換開銷與快取失效問題，隨後重新觀察系統整體'
      + '遷移負載是否下降。'
    )
    const tagged = []
    const zh = linkifyNextCheckLines(
      '下一步檢查 (Next check)\n'
      + `nextstep:{${zhAction}}\n`,
      [{
        label: 'Inspect core migrations',
        prompt: 'Inspect Core Migrations in the current scope.',
        kind: 'statistics',
      }],
      null,
      tagged,
    )
    assert.deepEqual(tagged, [zhAction])
    assert.match(zh, /btfnext:text\/0/)
    assert.doesNotMatch(zh, /btfnext:run\/0/)
    assert.match(zh, /\[Run\]/)
    assert.ok(zh.includes(zhAction))
    assert.doesNotMatch(zh, /nextstep:/)
    const plain = []
    const unbraced = linkifyNextCheckLines(
      'nextstep: Pin CS[20] to one core\n',
      null,
      null,
      plain,
    )
    assert.deepEqual(plain, ['Pin CS[20] to one core'])
    assert.match(unbraced, /btfnext:text\/0/)
    assert.match(unbraced, /Pin CS\[20\] to one core \[Run\]\(btfnext:text\/0\)/)
    assert.doesNotMatch(unbraced, /nextstep:/)
    const prev = extractEvidencePanelPayload('correlate_events', {
      ok: true,
      data: {
        task: 'CS[22]',
        events: [{ kind: 'migration', detail: 'c0->c1', time: 1487000 }],
        correlation: 0.9,
      },
    })
    const late = extractEvidencePanelPayload('plan_investigation', {
      ok: true,
      message: '1 next step(s)',
      data: {
        steps: [{
          label: 'Verify mutex contention',
          prompt: 'Verify mutex contention in the current scope.',
          kind: 'verify',
        }],
      },
    })
    assert.ok(late)
    assert.equal(late.conclusion, undefined)
    const merged = mergeEvidencePanelPayload(prev, late)
    assert.equal(merged.conclusion, prev.conclusion)
    assert.equal(merged.next_steps[0].label, 'Verify mutex contention')
  })

  it('skips Collect scoped evidence after investigate has already run', () => {
    const out = refreshEvidencePanelNextSteps({
      conclusion: 'Mutex stall',
      confidence: 'low',
      coverage: { percent: 20 },
      investigation_case: { tools_executed: ['investigate'] },
    })
    assert.equal(
      (out.next_steps || []).some(s => s.label === 'Collect scoped evidence'),
      false,
    )
    const again = refreshEvidencePanelNextSteps({
      conclusion: 'Mutex stall',
      confidence: 'low',
      coverage: { percent: 20 },
    })
    assert.equal(
      (again.next_steps || []).some(s => s.label === 'Collect scoped evidence'),
      true,
    )
  })

  it('appends missing nextstep tags from host next_steps', () => {
    const prose = (
      'Remaining Findings\n'
      + '[WARNING] Off-CPU (id=blocking): check Med[267].\n'
    )
    const out = ensureNextstepLines(prose, [{
      label: 'Off-CPU',
      prompt: 'Investigate remaining finding Off-CPU (id=blocking).',
      kind: 'investigate',
    }])
    assert.match(out, /nextstep:\{Investigate remaining finding Off-CPU/)
    assert.equal(ensureNextstepLines(out, [{
      label: 'Off-CPU',
      prompt: 'Investigate remaining finding Off-CPU (id=blocking).',
      kind: 'investigate',
    }]).split('nextstep:').length - 1, 1)
  })
})
