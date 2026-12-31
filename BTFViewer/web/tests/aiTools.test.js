import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  AI_MALFORMED_FUNCTION_CALL_NUDGE,
  AI_RAW_METRIC_PRIORITY,
  AI_TOOL_PROMPT,
  AI_TOOL_SYSTEM_ADDENDUM,
  AI_VIEWER_TOOL_NAMES,
  GEMINI_SKIP_THOUGHT_SIGNATURE,
  aiViewerTools,
  btfHighlightHref,
  btfJumpHref,
  btfRangeHref,
  buildAiReportCsv,
  buildAiReportHtml,
  parseBtfHighlightHref,
  parseBtfJumpHref,
  parseBtfRangeHref,
  extractToolCalls,
  canonicalToolName,
  looksLikeNextstepPseudoTool,
  ensureGeminiThoughtSignatures,
  isMalformedFunctionCallFinish,
  mergeToolCalls,
  needsGeminiThoughtSignatures,
  canonicalAssistantToolMessage,
  normalizeDistributionMetric,
  normalizeRawMetric,
  normalizeToolChatMessages,
  parseAiAutoApply,
  parseToolCallsFromText,
  queryRawMetric,
  distributionTraceContext,
  resolveCoreKey,
  resolveTaskKey,
  clusterIncidentsTool,
  detectPriorityInversionHost,
  findRelatedFindingsFinding,
  searchTimelineHits,
  stripParsedToolMarkup,
  summariseToolCall,
  classifyViewerTool,
  formatToolActionLabel,
  toolBatchAutoRuns,
  toolMutatesGui,
  toolResultMessage,
  validateToolCall,
  filterEntriesForAiReport,
} from '../src/utils/aiTools.js'

describe('aiTools', () => {
  it('exports the viewer tools (functional aliases are not schemas)', () => {
    const names = aiViewerTools().map(t => t.function.name)
    const hidden = ['plan_investigation', 'optimize', 'generate_experiment_plan',
      'cluster_incidents', 'analyze_temporal_causality']
    assert.deepEqual(names, AI_VIEWER_TOOL_NAMES.filter(n => !hidden.includes(n)))
    for (const h of hidden) assert.ok(!names.includes(h))
    assert.ok(names.includes('add_annotation'))
    assert.ok(names.includes('query_raw_metric'))
    assert.ok(names.includes('export_report'))
  })

  it('canonicalises near-miss tool names and drops nextstep: prose', () => {
    // Reported bug: `unknown tool "nextstep:open_statistics"`.
    for (const raw of ['nextstep:open_statistics', 'nextstep:open statistics',
      'nextstep: open statistics', 'open_statistics', 'open_stats']) {
      assert.equal(canonicalToolName(raw), 'open_statistics_section', raw)
    }
    assert.equal(canonicalToolName('functions.set_cursors'), 'set_cursors')
    assert.equal(canonicalToolName('zoom'), 'zoom_to_range')
    assert.ok(!AI_VIEWER_TOOL_NAMES.includes(canonicalToolName('nextstep:verify the boost')))
    assert.ok(!AI_VIEWER_TOOL_NAMES.includes(canonicalToolName('nextstep:zoom')))
    assert.equal(looksLikeNextstepPseudoTool('nextstep:zoom'), true)
    assert.equal(looksLikeNextstepPseudoTool('zoom'), false)

    const got = extractToolCalls({ tool_calls: [{ function: {
      name: 'nextstep:open statistics', arguments: JSON.stringify({ section: 'cores' }) } }] })
    assert.deepEqual(got.map(c => c.name), ['open_statistics_section'])
    const dropped = extractToolCalls({ tool_calls: [{ function: {
      name: 'nextstep:verify the boost', arguments: '{}' } }] })
    assert.deepEqual(dropped, [])
  })

  it('validates set_cursors and zoom_to_range', () => {
    const a = validateToolCall('set_cursors', { timestamps: [1, 2] })
    assert.equal(a.error, '')
    assert.deepEqual(a.args.timestamps, [1, 2])
    const z = validateToolCall('zoom_to_range', { start_time: 20, end_time: 10 })
    assert.equal(z.error, '')
    assert.equal(z.args.start_time, 10)
    assert.equal(z.args.end_time, 20)
    assert.ok(validateToolCall('set_cursors', { timestamps: [] }).error)
    const clipped = validateToolCall('set_cursors', { timestamps: [...Array(12).keys()] })
    assert.equal(clipped.args.timestamps.length, 8)
    assert.ok(validateToolCall('zoom_to_range', { start_time: 5, end_time: 5 }).error)
  })

  it('validates highlight, view mode, and corridor tools', () => {
    const hl = validateToolCall('highlight_task', { task_name_or_id: '  PS[228] ' })
    assert.equal(hl.error, '')
    assert.equal(hl.args.task_name_or_id, 'PS[228]')
    const clear = validateToolCall('highlight_task', { task_name_or_id: '' })
    assert.equal(clear.args.task_name_or_id, '')
    const mode = validateToolCall('set_view_mode', { mode: 'CORE', orientation: 'v' })
    assert.deepEqual(mode.args, { mode: 'core', orientation: 'vertical' })
    const horiz = validateToolCall('set_view_mode', { mode: 'task', orientation: 'horiz' })
    assert.equal(horiz.args.orientation, 'horizontal')
    assert.ok(validateToolCall('set_view_mode', { mode: 'gantt' }).error)
    const pair = validateToolCall('open_corridor_inspector', { core_from: ' 0 ', core_to: 'Core_1' })
    assert.deepEqual(pair.args, { core_from: '0', core_to: 'Core_1' })
    const open = validateToolCall('open_corridor_inspector', {})
    assert.deepEqual(open.args, { core_from: '', core_to: '' })
  })

  it('summarises each viewer tool', () => {
    assert.match(summariseToolCall('set_cursors', { timestamps: [10, 20] }), /10/)
    assert.match(summariseToolCall('zoom_to_range', { start_time: 10, end_time: 20 }), /Zoom to range/)
    assert.match(summariseToolCall('highlight_task', { task_name_or_id: 'PS[228]' }), /PS\[228\]/)
    assert.match(summariseToolCall('highlight_task', { task_name_or_id: '' }), /Clear/)
    assert.match(summariseToolCall('set_view_mode', { mode: 'core', orientation: 'vertical' }), /core/)
    assert.match(summariseToolCall('open_corridor_inspector', { core_from: 'Core_0', core_to: 'Core_1' }), /Core_0/)
    assert.equal(summariseToolCall('open_corridor_inspector', {}), 'Open corridor inspector')
  })

  it('validates annotation, query_raw_metric, and export_report', () => {
    const ann = validateToolCall('add_annotation', { time: 1805120, note: '  spike  ' })
    assert.equal(ann.error, '')
    assert.equal(ann.args.note, 'spike')
    assert.ok(validateToolCall('add_annotation', { time: 1, note: '' }).error)
    const q = validateToolCall('query_raw_metric', { task: 'Low[266]', metric: 'pi' })
    assert.equal(q.error, '')
    assert.equal(q.args.metric, AI_RAW_METRIC_PRIORITY)
    assert.ok(validateToolCall('query_raw_metric', { task: 'Low[266]', metric: 'nope' }).error)
    const exp = validateToolCall('export_report', {})
    assert.equal(exp.args.format, 'html')
    assert.equal(validateToolCall('export_report', { format: 'CSV' }).args.format, 'csv')
    assert.match(summariseToolCall('add_annotation', { time: 1805120, note: 'spike' }), /1805120/)
    assert.equal(toolMutatesGui('add_annotation'), true)
    assert.equal(toolMutatesGui('query_raw_metric'), false)
    assert.equal(toolBatchAutoRuns([{ name: 'query_raw_metric' }]), true)
    assert.equal(toolBatchAutoRuns([{ name: 'export_report' }]), true)
    assert.equal(toolBatchAutoRuns([
      { name: 'generate_report' }, { name: 'export_report' },
    ]), true)
    assert.equal(toolBatchAutoRuns([{ name: 'set_cursors' }]), true)
    assert.equal(classifyViewerTool('set_cursors'), 'Navigation')
    assert.equal(classifyViewerTool('add_annotation'), 'Annotation')
    assert.equal(classifyViewerTool('export_report'), 'Export')
    assert.equal(classifyViewerTool('query_raw_metric'), 'Calculation')
    assert.match(
      formatToolActionLabel('set_cursors', { timestamps: [10, 20] }),
      /^\[Navigation\]/,
    )
    assert.equal(toolBatchAutoRuns([
      { name: 'set_cursors' }, { name: 'zoom_to_range' }, { name: 'highlight_task' },
    ]), true)
    assert.equal(toolBatchAutoRuns([
      { name: 'query_raw_metric' }, { name: 'add_annotation' },
    ]), false)
    assert.equal(normalizeRawMetric('priority-inheritance'), AI_RAW_METRIC_PRIORITY)
    // New Statistics sections exposed through query_raw_metric (A1/A3/A4).
    assert.equal(normalizeRawMetric('activation'), 'activation')
    assert.equal(normalizeRawMetric('release jitter'), 'activation')
    assert.equal(normalizeRawMetric('starvation'), 'ready_gap')
    assert.equal(normalizeRawMetric('ready-gap'), 'ready_gap')
    assert.equal(normalizeRawMetric('switch reason'), 'switch_reason')
    assert.equal(normalizeRawMetric('voluntary'), 'switch_reason')
    assert.equal(normalizeRawMetric('interrupt_latency'), 'interrupt_latency')
    assert.equal(normalizeRawMetric('irq latency'), 'interrupt_latency')
    assert.equal(normalizeRawMetric('latency'), '')
    assert.equal(normalizeRawMetric('blocking'), 'blocking')
    assert.equal(normalizeDistributionMetric('latency'), '')
    assert.equal(normalizeDistributionMetric('blocking'), 'blocking')
    assert.match(
      validateToolCall('analyze_distribution', { metric: 'latency', task: 'Low[266]' }).error,
      /interrupt latency/,
    )
  })

  it('validates clear_marks, reset_view, search_timeline, trigger_compare', () => {
    const clr = validateToolCall('clear_marks', {})
    assert.equal(clr.error, '')
    assert.equal(clr.args.what, 'all')
    assert.equal(validateToolCall('clear_marks', { what: 'marks' }).args.what, 'all')
    assert.ok(validateToolCall('clear_marks', { what: 'nope' }).error)
    assert.equal(validateToolCall('reset_view', {}).error, '')
    const s = validateToolCall('search_timeline', { query: 'TICK', mode: 'tags' })
    assert.equal(s.error, '')
    assert.equal(s.args.mode, 'tags')
    assert.ok(validateToolCall('search_timeline', { query: '' }).error)
    const cmp = validateToolCall('trigger_compare', { tab_a: '0', tab_b: 'tickless' })
    assert.equal(cmp.args.tab_b, 'tickless')
    assert.equal(toolMutatesGui('clear_marks'), true)
    assert.equal(toolMutatesGui('reset_view'), true)
    assert.equal(toolMutatesGui('search_timeline'), false)
    assert.equal(toolBatchAutoRuns([{ name: 'search_timeline' }]), true)
    assert.equal(toolBatchAutoRuns([{ name: 'trigger_compare' }]), true)
    assert.equal(toolBatchAutoRuns([
      { name: 'search_timeline' }, { name: 'clear_marks' },
    ]), false)
    assert.match(summariseToolCall('clear_marks', { what: 'all' }), /all/)
    assert.equal(summariseToolCall('reset_view', {}), 'Reset view')
  })

  it('find_critical_path accepts singleton timestamp arrays', () => {
    const v = validateToolCall('find_critical_path', {
      task: 'Med[267]',
      timestamp: [3087194],
    })
    assert.equal(v.error, '')
    assert.equal(v.args.task, 'Med[267]')
    assert.equal(v.args.timestamp, 3087194)
    const label = summariseToolCall('find_critical_path', {
      task: 'Med[267]',
      timestamp: [3087194],
    })
    assert.match(label, /3087194/)
    assert.equal(label.includes('[3087194]'), false)
  })

  it('verify_claim accepts hypothesis alias and subject/object', async () => {
    const { coerceClaimText } = await import('../src/utils/aiTools.js')
    assert.equal(
      coerceClaimText({ hypothesis: 'mutex hold blocks Low[266]' }),
      'mutex hold blocks Low[266]',
    )
    const v = validateToolCall('verify_claim', {
      hypothesis: 'blocking warning is mutex-related',
    })
    assert.equal(v.error, '')
    assert.equal(v.args.claim, 'blocking warning is mutex-related')
    const v2 = validateToolCall('verify_claim', {
      subject: 'MutexA', object: 'Low[266]',
    })
    assert.equal(v2.error, '')
    assert.equal(v2.args.claim, 'MutexA causes Low[266]')
    assert.match(validateToolCall('verify_claim', {}).error, /claim must be/)
  })

  it('filterEntriesForAiReport drops all tool-usage cards', () => {
    const kept = filterEntriesForAiReport([
      {
        role: 'assistant',
        content: 'Blocking is mutex-related.',
        tools: [{ name: 'investigate', status: 'applied' }],
      },
      {
        role: 'assistant',
        content: '',
        tools: [
          { name: 'query_raw_metric', status: 'applied' },
          { name: 'query_raw_metric', status: 'applied' },
        ],
      },
      { role: 'user', content: 'why' },
      { role: 'evidence', content: '**Verdict:** Suspected' },
    ])
    assert.equal(kept.length, 3)
    assert.equal(kept[0].content, 'Blocking is mutex-related.')
    assert.equal('tools' in kept[0], false)
    assert.equal(kept[1].role, 'user')
    assert.equal(kept[2].role, 'evidence')
  })

  it('searchTimelineHits wraps Find', () => {
    const out = searchTimelineHits(
      { segByMergeKey: new Map(), taskRepr: new Map(), migrations: [] },
      'watch',
      'contains',
      [{ ns: 500, label: 'watchdog timeout' }],
    )
    assert.equal(out.ok, true)
    assert.deepEqual(out.data.times, [500])
    assert.equal(out.data.count, 1)
    assert.equal(searchTimelineHits(null, '', 'contains').ok, false)
    assert.equal(searchTimelineHits(null, 'x', 'contains').message, 'No trace loaded')
    const badRe = searchTimelineHits(
      { segByMergeKey: new Map(), taskRepr: new Map(), migrations: [] },
      '[',
      'regex',
    )
    assert.equal(badRe.ok, false)
    assert.match(badRe.message, /Regex/)
  })

  it('queryRawMetric returns priority episodes', () => {
    const mk = '\x00266\x00Low'
    const ep = {
      mk, taskLabel: 'Low[266]', basePri: 1, peakPri: 4,
      startNs: 3100000, stopNs: 3134000, inherited: true,
      inversionSuspect: true, mediumTasks: [{ label: 'Med[267]' }],
      pattern: 'Mutex inherit L/M/H (Med[267])',
    }
    const trace = {
      tasks: ['Low[266]', 'Med[267]'],
      taskRepr: new Map([[mk, 'Low[266]']]),
      segByMergeKey: new Map([[mk, [{ task: 'Low[266]', start: 3090000, end: 3095000, core: 'Core_0' }]]]),
      priorityEpisodes: [ep],
      priorityEpisodesByMk: new Map([[mk, [ep]]]),
      migrationsByMk: new Map(),
      stiEvents: [],
    }
    const out = queryRawMetric(trace, 'Low[266]', 'priority_inheritance')
    assert.equal(out.ok, true)
    assert.equal(out.data.count, 1)
    assert.equal(out.data.episodes[0].peak_pri, 4)
    assert.ok(out.data.episodes[0].medium_tasks.includes('Med[267]'))
    const execOut = queryRawMetric(trace, 'Low[266]', 'execution')
    assert.equal(execOut.data.count, 1)
    const miss = queryRawMetric(trace, 'NoSuch', 'execution')
    assert.equal(miss.ok, false)

    // New A1/A3/A4 metrics are recognized (not "metric must be one of …") and
    // take the same unknown-task path as the others.
    for (const metric of ['activation', 'ready_gap', 'switch_reason']) {
      const r = queryRawMetric(trace, 'NoSuch', metric)
      assert.equal(r.ok, false, metric)
      assert.match(r.message, /Unknown task/, metric)
    }
    // A resolvable task with no gap/activation data still succeeds with an
    // empty aggregate rather than throwing.
    const sr = queryRawMetric(trace, 'Low[266]', 'switch_reason')
    assert.equal(sr.ok, true)
    assert.equal(sr.data.metric, 'switch_reason')
    assert.ok(sr.data.aggregate)
  })

  it('distributionTraceContext harvests tick gaps and execution slices', () => {
    const mk = 'CS[22]'
    const trace = {
      tasks: ['CS[22]'],
      tickStiTimes: [0, 1000, 2000, 4000],
      taskRepr: new Map([[mk, 'CS[22]']]),
      segByMergeKey: new Map([
        [mk, [
          { task: 'CS[22]', start: 0, end: 10, core: 'Core_0' },
          { task: 'CS[22]', start: 20, end: 40, core: 'Core_0' },
        ]],
      ]),
    }
    const ticks = distributionTraceContext(trace, '', 'tick')
    assert.deepEqual(ticks.values, [1000, 1000, 2000])
    assert.equal(ticks.source, 'btf')
    const execs = distributionTraceContext(trace, 'CS[22]', 'execution')
    assert.deepEqual(execs.values, [10, 20])
    const gaps = distributionTraceContext(trace, 'CS[22]', 'blocking')
    assert.deepEqual(gaps.values, [10])
  })

  it('gives each finding one row in the report', () => {
    const findings = [
      'Analysis Findings (full trace)',
      '',
      'Heuristic summary of load balance and high load.',
      '',
      '1. [INFO] id=top_cpu Highest CPU consumers',
      '   High CPU share: Med[151] (13.8%).',
      '',
      '2. [WARNING] id=pi Priority inversion suspected',
      '   Low[150] is slow; High[268] waits.',
      '   evidence: boost jump:1234',
      '',
      '3. [ERROR] Deadline miss',
      '',
      'Dismissed:',
      '  - Tick jitter (id=tick): known',
    ].join('\n')
    let html = buildAiReportHtml({ findings })
    const table = html.split('Ranked findings</h2>')[1].split('</table>')[0]
    const rows = [...table.matchAll(/<tr><td>(.*?)<\/td><td>(.*?)<\/td><td>(.*?)<\/td>/g)].map(m => m.slice(1))
    assert.deepEqual(rows, [
      ['High', 'Deadline miss', '—'],
      ['Medium', 'Priority inversion suspected — Low[150] is slow; High[268] waits.', 'Low[150]'],
      ['Info', 'Highest CPU consumers — High CPU share: Med[151] (13.8%).', 'Med[151]'],
    ])
    // The executive summary names the worst finding, not the heading.
    assert.match(html.split('Executive summary</h2>')[1].split('</details>')[0], /<p>Deadline miss<\/p>/)

    html = buildAiReportHtml({
      findings: 'Analysis Findings\n\nHeuristic summary.\n\nNo findings under the current rules\n',
    })
    assert.match(html, /<p>No ranked findings\.<\/p>/)
    assert.match(html, /<p>No consolidated finding yet\.<\/p>/)
    assert.match(html, />Insufficient data<\/span>/)
  })

  it('builds AI report CSV and HTML', () => {
    const csv = buildAiReportCsv({
      meta: { file: 'demo.btf' },
      gui: { cursors: [10, 20], view_mode: 'task' },
      findings: '1. [WARNING] Thrash',
      annotations: [{ time: 15, note: 'spike' }],
      conversation: 'You:\nhello\n',
    })
    assert.match(csv, /demo\.btf/)
    assert.match(csv, /spike/)
    const html = buildAiReportHtml({
      meta: { file: 'demo.btf' },
      gui: { highlight: 'Low[266]', cursors: [10, 20] },
      findings: '1. [WARNING] Thrash on Med[267]',
      annotations: [{ time: 1, note: 'n' }],
      conversationHtml: '<p>hi</p>',
      evidencePayload: {
        conclusion: 'Med[267] off-CPU',
        evidence: [
          { label: 'off-CPU Med[267]', time: 15, start: 12, stop: 15.5 },
          { label: 'outside', time: 99 },
        ],
        trace_time_unit: 'us',
        evidence_quality: { band: 'medium', flags: { direct_evidence: true } },
        falsify: { next_check: 'Open preemption' },
      },
      analysisComplete: true,
    })
    assert.match(html, /<td>3\.5 µs<\/td>/)
    assert.match(html, /AI Diagnostic Report/)
    assert.match(html, /BTFViewer/)
    assert.match(html, /class="report-head"/)
    assert.match(html, /fill="#1C3A6E"/)
    assert.match(html, /Low\[266\]/)
    assert.match(html, /<p>hi<\/p>/)
    assert.match(html, /Executive summary/)
    assert.match(html, /Coverage summary/)
    assert.match(html, /Appendix/)
    assert.match(html, /Conversation export/)
    assert.match(html, /Rejected evidence/)
    assert.match(html, /In scope/)
    assert.match(html, /class="report-toc"/)
    assert.match(html, /data-toc="expand"/)
    assert.match(html, /data-toc="collapse"/)
    assert.match(html, /Expand all/)
    assert.match(html, /Collapse all/)
    assert.match(html, /<details class="report-card"/)
    assert.match(html, /details\.report-appendix/)
    assert.match(html, /Excluded/)
  })

  it('resolves core aliases like CLI Core_0 / 0 / c0', () => {
    const cores = ['Core_0', 'Core_1', 'Core_10']
    assert.equal(resolveCoreKey('Core_0', cores), 'Core_0')
    assert.equal(resolveCoreKey('0', cores), 'Core_0')
    assert.equal(resolveCoreKey('c1', cores), 'Core_1')
    assert.equal(resolveCoreKey('C0', cores), 'Core_0')
    assert.equal(resolveCoreKey('C1', cores), 'Core_1')
    assert.equal(resolveCoreKey('Core_2', ['Core_0', 'Core_1', 'Core_2']), 'Core_2')
    assert.equal(resolveCoreKey('Core 10', cores), 'Core_10')
    assert.equal(resolveCoreKey('core_1', cores), 'Core_1')
    assert.equal(resolveCoreKey('99', cores), null)
    assert.equal(resolveCoreKey('', cores), null)
  })

  it('extracts OpenAI tool_calls', () => {
    const calls = extractToolCalls({
      tool_calls: [{
        id: 'c1',
        function: { name: 'highlight_task', arguments: '{"task_name_or_id":"Low[266]"}' },
      }],
    })
    assert.equal(calls[0].name, 'highlight_task')
    assert.equal(calls[0].arguments.task_name_or_id, 'Low[266]')
    assert.match(summariseToolCall(calls[0].name, calls[0].arguments), /Low\[266\]/)
    const asStr = extractToolCalls({
      tool_calls: JSON.stringify([{
        id: 'c2',
        name: 'set_view_mode',
        arguments: { mode: 'core' },
      }]),
    })
    assert.equal(asStr[0].name, 'set_view_mode')

    const emptyId = extractToolCalls({
      tool_calls: [{
        id: '',
        function: { arguments: '{}' },
        extra_content: { google: { function_call: { name: 'investigate' } } },
      }],
    })
    assert.equal(emptyId[0].name, 'investigate')
    assert.equal(emptyId[0].id, 'call_0')
    const parts = extractToolCalls({
      content: [{ functionCall: { name: 'query_raw_metric', args: { metric: 'sync' } } }],
    })
    assert.equal(parts[0].name, 'query_raw_metric')
    assert.equal(parts[0].arguments.metric, 'sync')
    const fixedIds = normalizeToolChatMessages([
      {
        role: 'assistant',
        tool_calls: [
          { id: '', type: 'function', function: { name: 'investigate', arguments: '{}' } },
          { id: '', type: 'function', function: { name: 'query_raw_metric', arguments: '{}' } },
        ],
      },
      { role: 'tool', tool_call_id: '', content: '{"ok":true}' },
      { role: 'tool', content: '{"ok":true}' },
    ])
    assert.deepEqual(fixedIds[0].tool_calls.map(c => c.id), ['call_0', 'call_1'])
    assert.deepEqual(
      fixedIds.filter(m => m.role === 'tool').map(m => m.name),
      ['investigate', 'query_raw_metric'],
    )
  })

  it('parses ```btftool fences and XML fallbacks', () => {
    const text = [
      'Zooming in.',
      '```btftool',
      '{"name": "set_cursors", "arguments": {"timestamps": [10, 20]}}',
      '```',
      '<tool_call>',
      '{"name": "zoom_to_range", "arguments": {"start_time": 10, "end_time": 20}}',
      '</tool_call>',
      '```btftool',
      '{"name": "set_view_mode", "arguments": {"mode": "core", "orientation": "v"}}',
      '```',
      '```btftool',
      '{"name": "open_corridor_inspector", "arguments": {"core_from": "0", "core_to": "1"}}',
      '```',
    ].join('\n')
    const calls = parseToolCallsFromText(text)
    assert.deepEqual(calls.map(c => c.name), [
      'set_cursors', 'set_view_mode', 'open_corridor_inspector', 'zoom_to_range',
    ])
    assert.deepEqual(calls[0].arguments.timestamps, [10, 20])
    assert.equal(calls[1].arguments.orientation, 'vertical')
    assert.equal(calls[2].arguments.core_from, '0')
    const stripped = stripParsedToolMarkup(text)
    assert.doesNotMatch(stripped, /btftool/)
    assert.doesNotMatch(stripped, /tool_call/)
    const merged = mergeToolCalls(
      [{ name: 'set_cursors', arguments: { timestamps: [10, 20] } }],
      calls,
    )
    assert.equal(merged.length, 4)
    assert.match(AI_TOOL_SYSTEM_ADDENDUM, /Use Mermaid/)
  })

  it('parses NDJSON ```btftool fences (several objects in one fence)', () => {
    const text = [
      'Focusing the segment.',
      '```btftool',
      '{"name": "set_cursors", "arguments": {"timestamps": [1036516, 1036826]}}',
      '{"name": "highlight_task", "arguments": {"task_name_or_id": "CS[24]"}}',
      '{"name": "zoom_to_range", "arguments": {"start_time": 1036400, "end_time": 1037000}}',
      '```',
    ].join('\n')
    const calls = parseToolCallsFromText(text)
    assert.deepEqual(calls.map(c => c.name), [
      'set_cursors', 'highlight_task', 'zoom_to_range',
    ])
    assert.deepEqual(calls[0].arguments.timestamps, [1036516, 1036826])
    assert.equal(calls[1].arguments.task_name_or_id, 'CS[24]')
    assert.equal(calls[2].arguments.start_time, 1036400)
    const stripped = stripParsedToolMarkup(text)
    assert.doesNotMatch(stripped, /btftool/)
    assert.doesNotMatch(stripped, /set_cursors/)
    assert.match(stripped, /Focusing the segment/)
    assert.match(AI_TOOL_SYSTEM_ADDENDUM, /minimum sufficient evidence tool/)
  })

  it('resolves task keys and auto-apply default', () => {
    assert.equal(resolveTaskKey('266', ['Idle[1]', 'Low[266]']), 'Low[266]')
    const ps = '\x00228\x00PS'
    const low = '\x00266\x00Low'
    assert.equal(resolveTaskKey('PS[228]', [ps, low]), ps)
    assert.equal(resolveTaskKey('228', [ps, low]), ps)
    assert.equal(resolveTaskKey('PS', [ps, low]), ps)
    assert.equal(
      resolveTaskKey('Low[266] (Core 0)', ['Idle[1]', 'Low[266]', 'High[268]']),
      'Low[266]',
    )
    assert.equal(resolveTaskKey('Mutex(0x80018700)', ['Idle[1]', 'Low[266]']), null)
    assert.equal(resolveTaskKey('Core_0', ['Idle[1]', 'Low[266]']), null)
    assert.equal(parseAiAutoApply(undefined), false)
    assert.equal(parseAiAutoApply(true), true)
    assert.match(AI_TOOL_SYSTEM_ADDENDUM, /Mermaid/)
    assert.equal(parseBtfJumpHref(btfJumpHref(1805120)), 1805120)
    assert.equal(parseBtfJumpHref('btfjump:1805120'), 1805120)
    assert.equal(btfRangeHref(1000, 2000), 'btfrange:1000/2000')
    assert.deepEqual(parseBtfRangeHref('btfrange:1000/2000'), { lo: 1000, hi: 2000 })
    assert.equal(parseBtfHighlightHref(btfHighlightHref('PS[228]')), 'PS[228]')
    // The data-highlight attribute of a diagram holds the plain name.
    for (const name of ['Load50%[7]', 'a%20b']) {
      assert.equal(parseBtfHighlightHref(btfHighlightHref(name)), name)
      assert.equal(parseBtfHighlightHref(btfHighlightHref(name), name), name)
    }
  })

  it('fills Gemini function_response.name on tool follow-ups', () => {
    const asst = canonicalAssistantToolMessage('Applying.', [
      { id: 'c1', name: 'set_cursors', arguments: { timestamps: [1, 2] } },
      { id: 'c2', name: 'highlight_task', arguments: { task_name_or_id: 'PS[228]' } },
    ])
    assert.equal(asst.tool_calls[0].function.name, 'set_cursors')
    const fixed = normalizeToolChatMessages([
      { role: 'user', content: 'fix inversion' },
      asst,
      { role: 'tool', tool_call_id: 'c1', content: '{"ok":true}' },
      { role: 'tool', tool_call_id: 'c2', content: '{"ok":true}' },
    ])
    assert.deepEqual(
      fixed.filter(m => m.role === 'tool').map(m => m.name),
      ['set_cursors', 'highlight_task'],
    )
    const byOrder = normalizeToolChatMessages([
      asst,
      toolResultMessage({ toolCallId: '', name: '', content: { ok: true } }),
      { role: 'tool', content: '{"ok":true}' },
    ])
    assert.deepEqual(
      byOrder.filter(m => m.role === 'tool').map(m => m.name),
      ['set_cursors', 'highlight_task'],
    )
    assert.ok(byOrder.filter(m => m.role === 'tool').every(m => m.tool_call_id))
  })

  it('preserves Gemini thought signatures and skips only the first missing call', () => {
    const sig = 'CvcQAdHtimRealSignature=='
    const extracted = extractToolCalls({
      role: 'assistant',
      tool_calls: [
        {
          id: 'c1',
          type: 'function',
          function: { name: 'set_cursors', arguments: '{"timestamps":[1,2]}' },
          extra_content: { google: { thought_signature: sig } },
        },
        {
          id: 'c2',
          type: 'function',
          function: {
            name: 'highlight_task',
            arguments: '{"task_name_or_id":"PS[228]"}',
          },
        },
      ],
    })
    assert.equal(extracted[0].thought_signature, sig)
    assert.equal(extracted[1].thought_signature, undefined)
    const canon = canonicalAssistantToolMessage(null, extracted)
    assert.equal(
      canon.tool_calls[0].extra_content.google.thought_signature,
      sig,
    )
    assert.equal(canon.tool_calls[1].extra_content, undefined)
    const again = normalizeToolChatMessages([canon])
    assert.equal(
      again[0].tool_calls[0].extra_content.google.thought_signature,
      sig,
    )
    const filled = ensureGeminiThoughtSignatures([
      canonicalAssistantToolMessage('Applying.', [
        { id: 'c1', name: 'highlight_task', arguments: { task_name_or_id: 'PS[228]' } },
        { id: 'c2', name: 'set_cursors', arguments: { timestamps: [1, 2] } },
      ]),
    ])
    assert.equal(
      filled[0].tool_calls[0].extra_content.google.thought_signature,
      GEMINI_SKIP_THOUGHT_SIGNATURE,
    )
    assert.equal(filled[0].tool_calls[1].extra_content, undefined)
    assert.equal(needsGeminiThoughtSignatures({
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
      preset: 'custom',
    }), true)
    assert.equal(needsGeminiThoughtSignatures({ preset: 'gemini' }), true)
    assert.equal(needsGeminiThoughtSignatures({
      baseUrl: 'http://127.0.0.1:11434/v1',
      model: 'gemini-2.5-flash',
      preset: 'ollama',
    }), false)
  })

  it('detects Gemini malformed function-call finish reasons', () => {
    assert.equal(isMalformedFunctionCallFinish({
      choices: [{
        finish_reason: 'functioncallfilter: malformedfunctioncall',
        message: { role: 'assistant' },
      }],
    }), true)
    assert.equal(isMalformedFunctionCallFinish({
      choices: [{
        finishReason: 'MALFORMED_FUNCTION_CALL',
        message: { role: 'assistant' },
      }],
    }), true)
    assert.equal(isMalformedFunctionCallFinish({
      choices: [{
        finish_reason: 'stop',
        message: { role: 'assistant' },
      }],
    }), false)
    assert.match(AI_MALFORMED_FUNCTION_CALL_NUDGE, /Do not call tools/)
  })
})


describe('AI tag alias search', () => {
  it('resolves aliases to canonical channels in default, exact, regex, and tags modes', () => {
    const trace = {tagChannels:['tag0_event','tag1_event'],segByMergeKey:new Map(),taskRepr:new Map(),stiEvents:[
      {target:'tag0_event',time:11,note:'1',event:'trigger',core:'Core_0'},
      {target:'tag1_event',time:22,note:'2',event:'trigger',core:'Core_0'},
    ]}
    const preferences={tag0_event:{format:'uint32',alias:'memory usage'},tag1_event:{format:'uint32',alias:'memory usage'}}
    for(const mode of ['contains','exact','regex','tags']) {
      const out=searchTimelineHits(trace,mode==='regex'?'^memory usage$':'MEMORY USAGE',mode,[],preferences)
      assert.equal(out.ok,true)
      assert.deepEqual(out.data.times,[11,22])
      assert.deepEqual(out.data.tag_channels,[{channel:'tag0_event',label:'memory usage'},{channel:'tag1_event',label:'memory usage'}])
    }
    assert.deepEqual(searchTimelineHits(trace,'tag0_event','tags',[],preferences).data.times,[11])
    delete preferences.tag0_event.alias
    assert.deepEqual(searchTimelineHits(trace,'memory usage','contains',[],preferences).data.times,[22])
  })
})

describe('time windows of the AI tools', () => {
  // Windows are given in ns, evidence times are in the unit of the trace.
  const findings = (...times) => times.map((t, i) => ({
    title: ['alpha', 'bravo', 'charlie'][i], text: `jump:${t}`, severity: 'warning', evidence: [{ time: t }],
  }))

  it('groups incidents', () => {
    const list = findings(1_500_000, 2_200_000, 2_200_900)
    const out = clusterIncidentsTool(list, { timeScale: 'us' })
    assert.deepEqual(out.data.incidents.map(r => r.size), [2, 1])
    assert.equal(out.data.window_ns, 1e6)
    assert.deepEqual(clusterIncidentsTool(list, { windowNs: 0, timeScale: 'us' }), out)
    assert.equal(clusterIncidentsTool(list).data.incidents.length, 1)
  })

  it('relates findings', () => {
    const near = window => findRelatedFindingsFinding(findings(1_000, 1_900, 900_000), {
      findingId: 'alpha', window, timeScale: 'us',
    }).data.related.filter(r => JSON.stringify(r).includes('within time window')).map(r => r.title)
    assert.deepEqual(near(1e6), ['bravo'])
    assert.deepEqual(near(1e3), [])
  })

  it('finds priority inversions of a minimum duration', () => {
    const trace = {
      timeScale: 'us',
      priorityEpisodes: [{
        mk: '\x001\x00Runner', startNs: 1000, stopNs: 3000, inherited: true, inversionSuspect: true,
      }],
    }
    const count = window => detectPriorityInversionHost(trace, [], { window }).data.count
    assert.deepEqual([null, 1e6, 3e6].map(count), [1, 1, 0])
  })
})

describe('task names in the AI tools', () => {
  it('finds a task by its name without the id if it is the only one', () => {
    const names = ['\x001\x00Runner', '\x0010\x00Sync0', 'Runner[1]', 'Sync0[10]']
    assert.equal(resolveTaskKey('Runner', names), 'Runner[1]')
    assert.equal(resolveTaskKey('runn', names), 'Runner[1]')
    assert.equal(resolveTaskKey('CS', [...names, 'CS[4]', 'CS[14]']), null)
    // A core or an id is not looked for inside the names of tasks.
    for (const want of ['C0', 'Core_0', '0']) assert.equal(resolveTaskKey(want, names), null, want)

    const mk = '\x001\x00Runner'
    const trace = {
      timeScale: 'us', tasks: [mk], taskRepr: new Map([[mk, 'Runner[1]']]),
      segByMergeKey: new Map([[mk, [{ task: 'Runner[1]', core: 'Core_0', start: 0, end: 100 }]]]),
    }
    const out = queryRawMetric(trace, 'Runner', 'execution')
    assert.equal(out.ok, true, out.message)
    assert.equal(out.data.count, 1)
  })
})

describe('the AI report at the cursors', () => {
  it('keeps events that lie exactly on a cursor', () => {
    const html = buildAiReportHtml({
      meta: {}, gui: { cursors: [1000, 2000] }, findings: '', conversationHtml: '',
      evidencePayload: {
        conclusion: 'x',
        evidence: [999, 1000, 1500, 2000].map(t => ({ label: `point${t}`, time: t, start: t, stop: t })),
      },
    })
    assert.equal(html.split('Excluded').length - 1, 1)
  })

  it('writes the cursors in full into the CSV', () => {
    assert.match(buildAiReportCsv({ gui: { cursors: [3087194, 3133007.5] } }), /3087194;3133007\.5/)
  })
})
