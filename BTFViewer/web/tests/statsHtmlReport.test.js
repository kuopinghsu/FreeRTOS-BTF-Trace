import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { buildTaskAliasMap, reportTextAnonymizer } from '../src/utils/anonymizeExport.js'
import { BTF_HTML_REPORT_CSS, REPORT_THEME_CSS } from '../src/utils/htmlReport.js'
import {
  STATS_HTML_EXTRA_CSS,
  evidenceRefsFromFindings,
  htmlEvidenceRefsCard,
  htmlFindingCards,
  htmlGlossary,
  htmlHealthBars,
  htmlInvestigateAnomalies,
  htmlInvestigationSection,
  htmlKpi,
  htmlMatrixHeatmap,
  htmlPercentileBars,
  htmlRankBars,
  htmlReportVerdict,
  htmlResponseP99Chart,
  htmlSchedulingBalanceChart,
  htmlScopeIdentityCard,
  htmlTagOverview,
  htmlTraceHealthCard,
  htmlUtilBarRow,
  htmlUtilSection,
  setReportTaskNameReplacer,
} from '../src/utils/statsHtmlReport.js'

describe('stats HTML helpers', () => {
  it('glossary avoids misleading terms', () => {
    const html = htmlGlossary({ rangeNote: '<li><strong>Cursor range:</strong> C1–C2</li>' })
    assert.match(html, /Statistics Notes/)
    assert.match(html, /highly uneven/)
    assert.match(html, /does not prove zero system load/)
    assert.doesNotMatch(html, /best metric for user experience/)
    assert.doesNotMatch(html, /0 = overload/)
    assert.match(html, /Off-CPU Gap/)
    assert.match(html, /not a stacked split/)
    assert.equal(html.includes('<li><li>'), false)
    assert.match(html, /Cursor range/)
  })

  it('finding cards include inspect links and no click-Max wording', () => {
    const html = htmlFindingCards([{
      severity: 'warning',
      title: 'Excessive core migration',
      text: 'CS[19] migrated often.',
      impact: 'Cache misses',
      evidence_text: '564 migrations',
      inspect: 'Core Migrations',
      confidence: 'Medium — heuristic threshold',
    }])
    assert.match(html, /finding-card/)
    assert.match(html, /href="#sec-core-migrations"/)
    assert.match(html, /Impact:/)
    assert.doesNotMatch(html, /click Max/)
  })

  it('scope card and investigate tabs are present', () => {
    const scope = htmlScopeIdentityCard({
      filename: 'example.btf.gz',
      scopeType: 'Full trace',
      start: '0 us',
      end: '2.4 s',
      duration: '2.4 s',
      cores: 4,
      filters: 'None',
      timestampMode: 'Trace capture origin (not wall-clock)',
      taskCount: 12,
    })
    assert.match(scope, /Analysis Scope/)
    assert.match(scope, /example\.btf\.gz/)
    const html = htmlInvestigateAnomalies({
      anomaliesTable: '<table></table>',
      worstTable: '<table></table>',
      patternsTable: '<table></table>',
      critPathTable: '<table></table>',
      critNote: '<p>overlap</p>',
    })
    assert.match(html, /Investigate Anomalies/)
    assert.match(html, /data-tab="crit"/)
    assert.match(html, /can overlap/)
  })

  it('evidence refs card from findings', () => {
    const refs = evidenceRefsFromFindings([{
      title: 'Excessive core migration',
      evidence_text: '564 migrations',
      evidence: [{ label: 'burst', time: 1487000 }],
    }], { formatNs: ns => `${(ns / 1e6).toFixed(3)} ms` })
    assert.equal(refs[0].label, 'Excessive core migration')
    assert.match(refs[0].time_text, /ms/)
    const html = htmlEvidenceRefsCard(refs)
    assert.match(html, /Evidence Refs/)
    assert.match(html, /Excessive core migration/)
    assert.equal(htmlEvidenceRefsCard([]), '')
  })

  it('KPI metric classes and verdict use theme tokens', () => {
    assert.match(htmlKpi('Core Utilization range', '1–2%', { kind: 'metric-util' }), /class="kpi metric-util"/)
    assert.match(htmlKpi('Worst response P99', '1 ms', { kind: 'metric-latency' }), /class="kpi metric-latency"/)
    assert.match(htmlKpi('Migration activity', '12', { kind: 'metric-migration' }), /class="kpi metric-migration"/)
    const html = htmlReportVerdict('warn', 'load balance 95%')
    assert.match(html, /class="report-verdict warn"/)
    assert.doesNotMatch(html, /style=/)
    assert.doesNotMatch(html, /#fdf3e3/)
    assert.match(REPORT_THEME_CSS, /--data-bar: #0284C7/)
    assert.equal(STATS_HTML_EXTRA_CSS.includes('--data-bar:'), false)
  })

  it('response P99 chart ranks top eight from the same rows', () => {
    const rows = [10, 80, 30, 90, 20, 70, 40, 60, 50, 100]
      .map((ns, i) => ({ task: `T${i + 1}`, p99_ns: ns }))
    const html = htmlResponseP99Chart(rows, { formatP99: ns => `${ns} ns` })
    assert.match(html, /Highest response P99/)
    assert.match(html, /T10/)
    assert.match(html, /100 ns/)
    assert.equal((html.match(/class="rank-bar"/g) || []).length, 8)
    assert.match(html, /width:100\.0%/)
    assert.doesNotMatch(html, /deadline/i)
  })

  it('load balance chart plots every sample and lowest callout', () => {
    const html = htmlSchedulingBalanceChart([
      { time: '1.01 s', score: 99, sigma: 1.1 },
      { time: '2.27 s', score: 58, sigma: 33.0 },
      { time: '3.22 s', score: 13, sigma: 29.9 },
      { time: '3.38 s', score: 39, sigma: 14.8 },
    ])
    assert.match(html, /Load balance over time/)
    assert.equal((html.match(/<circle/g) || []).length, 4)
    assert.match(html, /<strong>13<\/strong>/)
    assert.match(html, /at 3\.22 s/)
    assert.match(html, /1\.01 s · Load balance 99 · Util σ 1\.1%/)
    assert.match(html, /chart-point-low/)
    assert.doesNotMatch(html, /data:image\/svg\+xml/)
    assert.equal(htmlSchedulingBalanceChart([]), '')
  })

  it('task health bars share the quantitative bar color', () => {
    const html = htmlHealthBars([
      { task: 'Worker[1]', score: 32, marks: { execution: 'jitter' } },
      { task: 'Idle[2]', score: 95, marks: {} },
    ])
    assert.doesNotMatch(html, /var\(--danger\)|var\(--warning\)|var\(--success\)/)
    assert.doesNotMatch(html, /background:/)
    assert.match(html, /class="fill" style="width:32%"/)
    assert.match(STATS_HTML_EXTRA_CSS, /\.pct-bar \.fill \{ height: 100%; border-radius: calc\(var\(--std-bar-r\) - 1px\); background: var\(--data-bar\); \}/)
  })

  it('bar rows hover and carry tooltips', () => {
    const health = htmlHealthBars([{ task: 'Worker[1]', score: 32, marks: { execution: 'jitter' } }])
    assert.match(health, /title="Worker\[1\]: score 32\/100 · execution"/)
    const ranked = htmlRankBars([['Worker[1]', 5, '5 ms']])
    assert.match(ranked, /<div class="rank-bar" title="Worker\[1\]: 5 ms">/)
    assert.doesNotMatch(ranked, /class="rank-bar-label" title=/)
    assert.match(STATS_HTML_EXTRA_CSS, /\.pct-bar:hover \.track \{ border-color: var\(--accent\); \}/)
    assert.match(STATS_HTML_EXTRA_CSS, /\.pct-bar:hover \.fill \{ filter: brightness\(1\.08\); \}/)
  })

  // The same cases as tests/test_stats_html.py.
  it('heat matrix keeps core names apart', () => {
    const cores = Array.from({ length: 12 }, (_, i) => `Core_${i}`)
    const html = htmlMatrixHeatmap(['0 ns'], cores, [cores.map(() => 1)], { title: 'T' })
    for (const core of cores) assert.ok(html.includes(`title="${core}">${core}</div>`), core)
    // The columns are wide enough for "Core_10".
    assert.ok(html.includes('style="--col-count:12;grid-template-columns:minmax(90px, 130px) '
      + 'repeat(12, minmax(calc(7ch + 16px), 1fr))"'))
    const short = htmlMatrixHeatmap(['0 ns'], cores.slice(0, 8), [cores.slice(0, 8).map(() => 1)], { title: 'T' })
    assert.ok(short.includes('class="heat-grid" style="--col-count:8"'))
  })

  const tagSamples = (...pairs) => pairs.map(([t, v]) => ({
    channel: 'tag3_event', label: 'Tag 3', timeNs: t, time: `${(t / 1000).toFixed(3)} ms`,
    value: v.toLocaleString('en-US'), valueNum: v, core: 'Core_0',
  }))

  it('tag overview lists no sample twice', () => {
    const count = (html, v) => html.split(`<td>${v}</td>`).length - 1
    assert.equal(count(htmlTagOverview(tagSamples([1400, 12])), 12), 1)
    const rising = htmlTagOverview(tagSamples([1100, 5], [1200, 9], [1300, 7]))
    for (const value of [5, 9, 7]) assert.equal(count(rising, value), 1)
  })

  it('tag overview shows times and values as the table does', () => {
    // Timestamps of a trace in µs.
    const html = htmlTagOverview(tagSamples([1100, 1234567], [1300, 2000000]))
    assert.ok(html.includes('>1.100 ms</text>'))
    assert.ok(html.includes('>1.300 ms</text>'))
    assert.ok(!html.includes('1100 ns'))
    assert.ok(html.includes('min 1,234,567 / max 2,000,000'))
  })

  it('table rows, heat cells and table tools respond to hover', () => {
    const css = STATS_HTML_EXTRA_CSS
    assert.match(css, /tbody tr:hover td,/)
    assert.match(css, /tbody tr:hover th,/)
    assert.match(css, /\.table-scroll tbody tr:hover td:first-child,/)
    assert.match(css, /\.table-scroll tbody tr:focus-within th:first-child \{ background: var\(--row-hover-bg\); \}/)
    assert.match(REPORT_THEME_CSS, /--row-hover-bg: #F1F5F9;/)
    // Declared after the stripe / sticky rules it has to win against.
    assert.ok(css.indexOf('tbody tr:nth-child(even) td {') < css.indexOf('tbody tr:hover td,'))
    assert.ok(css.indexOf('.table-scroll tbody tr:nth-child(even) td:first-child {')
      < css.indexOf('.table-scroll tbody tr:hover td:first-child,'))
    // Heat cells outline instead of restyling: the value keeps its heat bin.
    assert.match(css, /\.heat-grid-cell:hover \{ outline: 2px solid var\(--accent\); outline-offset: -2px; \}/)
    assert.match(css, /\.table-search:hover \{ border-color: var\(--accent\); \}/)
    assert.match(css, /\.table-search:focus-visible \{/)
    assert.match(css, /\.table-action:focus-visible \{/)
    assert.match(css, /\.table-check:hover \{ color: var\(--accent\); cursor: pointer; \}/)
    assert.match(css, /thead th\.sortable:hover \{ background: var\(--accent-soft\); \}/)
  })

  it('print keeps table headers instead of hiding every sortable th', () => {
    const printCss = BTF_HTML_REPORT_CSS.split('@media print {')[1].split('\n}')[0]
    assert.doesNotMatch(printCss, /\.sortable \{ display: none/)
    assert.doesNotMatch(printCss, /\.ai-ev-panel-toggle, \.sortable/)
    assert.match(printCss, /\.sortable \{ cursor: default; \}/)
    assert.match(printCss, /\.ai-ev-panel-toggle \{ display: none !important; \}/)
  })

  it('KPI without a status kind gets the accent outline', () => {
    const css = STATS_HTML_EXTRA_CSS
    const base = css.split('.kpi {')[1].split('}')[0]
    const strip = css.split('.kpi::before {')[1].split('}')[0]
    assert.match(base, /border: 1px solid var\(--accent-border\);/)
    assert.match(strip, /background: var\(--accent\);/)
    assert.equal(strip.includes('var(--line-strong)'), false)
    assert.match(css, /\.kpi\.warn \{ border-color: var\(--warn-border\); \}/)
    assert.match(htmlKpi('Total migrations', '18,992'), /<article class="kpi">/)
  })

  it('all report bars share one track geometry', () => {
    const css = STATS_HTML_EXTRA_CSS
    for (const name of ['.util-bar {', '.rank-bar-track {', '.pct-bar .track {']) {
      const rule = css.split(name)[1].split('}')[0]
      assert.match(rule, /height: var\(--std-bar-h\)/, name)
      assert.match(rule, /border-radius: var\(--std-bar-r\)/, name)
      assert.match(rule, /var\(--bar-track-bg\)/, name)
      assert.match(rule, /var\(--bar-track-border\)/, name)
    }
    for (const name of ['.util-bar-fill, .util-row-task .util-bar-fill {',
      '.rank-bar-fill {', '.pct-bar .fill {']) {
      const rule = css.split(name)[1].split('}')[0]
      assert.match(rule, /height: 100%/, name)
      assert.match(rule, /border-radius: calc\(var\(--std-bar-r\) - 1px\)/, name)
    }
    const legend = css.split('.heat-legend-bar {')[1].split('}')[0]
    assert.match(legend, /height: var\(--std-bar-h\)/)
    assert.match(legend, /border-radius: var\(--std-bar-r\)/)
    assert.match(REPORT_THEME_CSS, /--std-bar-h: 10px;/)
    assert.equal(css.includes('height: 8px'), false)
    assert.equal(css.includes('height: 12px'), false)
    assert.equal((css.match(/border-radius: 4px/g) || []).length, 1)
  })

  it('util section places lead markup after the heading', () => {
    const html = htmlUtilSection(
      'Core Utilization (excl. IDLE/TICK)',
      [['Core_0', 72.28], ['Core_1', 0]],
      'core',
      { leadHtml: "<svg class='lb-gauge-svg'></svg>" },
    )
    assert.ok(html.indexOf('lb-gauge-svg') < html.indexOf('util-list'))
    assert.match(html, /title="Core_0: 72\.3%"/)
    assert.match(html, /class="util-bar-fill" style="width:72\.3%"/)
    assert.match(html, /class="util-list util-list-core"/)
    assert.match(htmlUtilSection('T', [['W', 5]], 'task'), /class="util-list"/)
    const empty = htmlUtilSection('Top Tasks by CPU', [], 'task', { leadHtml: '<i>x</i>' })
    assert.match(empty, /<i>x<\/i>/)
    assert.match(empty, /class="empty"/)
    assert.match(htmlUtilBarRow('W', 5, 'task'), /util-row-task/)
    assert.equal((STATS_HTML_EXTRA_CSS.match(/\.util-bar \{/g) || []).length, 1)
  })
})

describe('anonymized report', () => {
  // Longer than every chart label, so a shortened label would show part of it.
  const NAME = 'Confidential_Motor_Controller'
  const task = `${NAME}[3]`
  const bar = { task, p50_ns: 1, p95_ns: 2, p99_ns: 3, max_ns: 3, score: 50, marks: {} }
  const parts = {
    kpi: () => htmlKpi('Worst response P99', '1 ms', { hint: task }),
    scope: () => htmlScopeIdentityCard({ filename: `${NAME}.btf`, filters: NAME, cores: 1 }),
    evidence: () => htmlEvidenceRefsCard(evidenceRefsFromFindings(
      [{ title: task, evidence_text: `${'x'.repeat(145)} ${task}` }])),
    ranks: () => htmlRankBars([[task, 1, '1']]),
    util: () => htmlUtilSection('Top Tasks by CPU', [[task, 10]], 'task'),
    p99: () => htmlResponseP99Chart([bar]),
    percentiles: () => htmlPercentileBars([bar]),
    health: () => htmlHealthBars([bar]),
    heatmap: () => htmlMatrixHeatmap([task], [task], [[5]], { title: 'Task × Core', extraCol: [task, [1], '%'] }),
    findings: () => htmlFindingCards([{ title: task, text: task, impact: NAME, evidence: [task] }]),
    traceHealth: () => htmlTraceHealthCard({
      checks: [{ summary: task, affectedEntities: [task], evidenceRefs: [NAME] }],
    }),
    notebook: () => htmlInvestigationSection({
      title: `${NAME} is late`,
      conclusion: `${NAME} starves`,
      bookmarks: [{ id: 'b', type: 'observation', title: task, note: NAME, refs: [{ kind: 'entity', entity: task }] }],
    }),
    tags: () => htmlTagOverview([{ channel: 'tag_1', label: `${NAME}_load`, value: '1', valueNum: 1, timeNs: 0 }]),
  }

  for (const [name, build] of Object.entries(parts)) {
    it(`${name}: no part of a task name is left`, () => {
      assert.match(build(), /Confid/)
      setReportTaskNameReplacer(reportTextAnonymizer(buildTaskAliasMap([NAME])))
      try {
        const html = build()
        assert.doesNotMatch(html, /Confid/)
        assert.match(html, /Task-1/)
      } finally {
        setReportTaskNameReplacer(null)
      }
      assert.match(build(), /Confid/)
    })
  }

  it('keeps headings and section links when a task has the same name', () => {
    setReportTaskNameReplacer(reportTextAnonymizer(buildTaskAliasMap(['Queue', 'High'])))
    try {
      assert.match(htmlUtilSection('Queue', [['Queue[1]', 1]], 'task'), /<h2>Queue<\/h2>.*Task-2\[1\]/)
      const card = htmlFindingCards([{ title: 'High[2]', inspect: 'Queue', confidence: 'High — measured' }])
      assert.match(card, /href="#sec-queue">Queue<\/a>/)
      assert.match(card, /Confidence:<\/strong> High/)
      assert.match(card, /Task-1\[2\]/)
    } finally {
      setReportTaskNameReplacer(null)
    }
  })

  it('keeps the titles of rows, tiles and charts when a task has the same name', () => {
    setReportTaskNameReplacer(reportTextAnonymizer(
      buildTaskAliasMap(['Start', 'Duration', 'Load', 'Core', 'Response', 'Sensor'])))
    try {
      const scope = htmlScopeIdentityCard({
        filename: 'Sensor.btf', scopeType: 'Full Trace', start: '0 us', end: '2 s', duration: '2 s',
        cores: 1, filters: 'None', timestampMode: 'x', taskCount: 6,
      })
      assert.match(scope, /<th>Start<\/th>.*<th>Duration<\/th>/)
      assert.match(scope, /<td>Task-5\.btf<\/td>/)
      assert.match(htmlKpi('Load balance', '90%', { hint: 'Sensor' }),
        /<div class="k">Load balance<\/div>.*<div class="s">Task-5<\/div>/)
      assert.match(htmlMatrixHeatmap(['a'], ['b'], [[1]], { title: 'Core migration count' }),
        />Core migration count</)
      assert.match(htmlPercentileBars([{ task: 'Sensor', p50_ns: 1, p95_ns: 2, p99_ns: 3 }]),
        />Response P50–P99<.*>Task-5</s)
    } finally {
      setReportTaskNameReplacer(null)
    }
  })
})
