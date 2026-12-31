import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  BTF_HTML_REPORT_CSS,
  HTML_REPORT_INTERACTIVE_SCRIPT,
  HTML_REPORT_TOC_CSS,
  HTML_REPORT_TOC_SCRIPT,
  htmlApplyCollapsibleToc,
  htmlSectionSlug,
} from '../src/utils/htmlReport.js'
import { STATS_TOC_GROUPS } from '../src/utils/statsHtmlReport.js'

describe('htmlReport TOC', () => {
  it('ships modern report-wide navigation and accessible table controls', () => {
    for (const marker of [
      'report-command-bar', 'Search report sections', 'report-match-count',
      'data-report-expand', 'data-report-reset', 'data-report-print',
      'section-link', 'back-to-top', "e.key === '/'", "e.key === 'Escape'",
      'aria-label="Search table rows"', "th.setAttribute('role', 'button')",
      'scroll-progress', 'IntersectionObserver', 'motion-ready', 'animateMetrics',
      'hydrateStatisticsCharts', 'addLineChart', 'addDonutChart',
      'Core utilization trend', 'Task CPU share', 'Migration flow share',
      'sec-core-pair-migration-summary', 'chart-active',
    ]) assert.match(HTML_REPORT_INTERACTIVE_SCRIPT, new RegExp(marker.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')))
  })

  it('statistics export TOC includes expand / collapse all', () => {
    const body = [
      '<!--TOC-->',
      '<section class="report-card analysis-findings"><h2>Analysis Findings</h2><p>x</p></section>',
      '<section class="report-card notes"><h2>Statistics Notes</h2><p>y</p></section>',
      '<section class="report-card"><h2>Core Migrations</h2><p>z</p></section>',
      HTML_REPORT_TOC_SCRIPT,
    ].join('\n')
    const html = htmlApplyCollapsibleToc(body, [
      'Analysis Findings',
      'Statistics Notes',
      'Core Utilization (excl. IDLE/TICK)',
      'Top Tasks by CPU (excl. IDLE/TICK)',
      'Trace Health (TICK)',
    ])
    assert.match(html, /Expand all/)
    assert.match(html, /Collapse all/)
    assert.match(html, /data-toc="expand"/)
    assert.match(html, /data-toc="collapse"/)
    assert.match(html, /setAllOpen/)
    assert.match(html, /toc-count/)
    assert.match(html, /report-toc-lead/)
    assert.match(html, new RegExp(`id="sec-${htmlSectionSlug('Analysis Findings')}" open`))
    assert.match(html, /Core Migrations/)
    assert.doesNotMatch(html, new RegExp(`id="sec-${htmlSectionSlug('Core Migrations')}" open`))
  })

  it('groups TOC entries and uses stable slugs', () => {
    const body = [
      '<!--TOC-->',
      '<section class="report-card"><h2>Analysis Scope</h2><p>s</p></section>',
      '<section class="report-card analysis-findings"><h2>Analysis Findings</h2><p>x</p></section>',
      '<section class="report-card"><h2>Core Migration Count</h2><p>z</p></section>',
      HTML_REPORT_TOC_SCRIPT,
    ].join('\n')
    const html = htmlApplyCollapsibleToc(body, ['Analysis Findings'], STATS_TOC_GROUPS)
    assert.match(html, /Overview and Findings/)
    assert.match(html, /Migrations and Core Affinity/)
    assert.match(html, /toc-groups/)
    assert.match(html, /id="sec-analysis-findings" open/)
    assert.match(html, /href="#sec-core-migration-count"/)
  })

  it('ends a card at its own closing tag', () => {
    const chat = [0, 1, 2].map(i => `<section class="msg user">m${i}</section>`).join('')
    const html = htmlApplyCollapsibleToc(
      '<!--TOC-->'
      + `<section class="report-card"><h2>Appendix</h2>${chat}<p>note</p></section>`
      + '<section class="report-card"><h2>Last</h2><p>z</p></section>')
    assert.ok(html.includes(`<summary><h2>Appendix</h2></summary>${chat}<p>note</p></details>`
      + '<details class="report-card" id="sec-last">'))
    assert.match(html, /2 sections/)
    assert.equal(html.split('</section>').length - 1, 3)
    // A card that is never closed stays as it is.
    const broken = '<section class="report-card"><h2>A</h2><section>x</section>'
    assert.equal(htmlApplyCollapsibleToc(broken), broken)
  })

  it('prints what waits for its animation', () => {
    const printed = BTF_HTML_REPORT_CSS.split('@media print {').at(-1).split('\n}\n')[0]
    for (const rule of [
      'animation: none !important',
      '.report-card.motion-ready, .kpi.kpi-animate { opacity: 1 !important;',
      '.metric-animate { opacity: 1 !important;',
      '.auto-chart .auto-donut { opacity: 1;',
      '.lb-value-red { opacity: 1 !important;',
    ]) assert.ok(printed.includes(rule), rule)
  })

  it('search hides the entries of the contents list', () => {
    // `display: flex` of the entries beats the browser's rule for `hidden`.
    assert.ok(HTML_REPORT_INTERACTIVE_SCRIPT.includes('li.hidden = !hit'))
    assert.ok(HTML_REPORT_TOC_CSS.includes('.report-toc li[hidden] { display: none; }'))
  })

  it('table columns sort by the value of the cell', () => {
    const body = HTML_REPORT_INTERACTIVE_SCRIPT.split('function parseVal(s) {')[1]
      .split('function compactVal')[0]
    const parseVal = new Function(`return function (s) {${body}`)()
    for (const column of [
      ['0.5%', '12.6%', '1,024%'],
      ['0/s', '0.40/s', '112.08/s', '1007.15/s · 1.462/tick', '1013.16/s'],
      ['−1560', '−683', '-11', '−8', '0', '+3'],
      ['−1.008 ms', '−264 µs', '0 ns', '+900 ns', '+101 µs', '+1.127 ms', '+2 s'],
      ['16.000 µs', '40.000 µs', '≥ 8.900 ms', '9.000 ms'],
      ['−3.9 pp', '0.0 pp', '+2.0 pp', '+14.5 pp'],
      ['−5.261 ms/s', '+4.856 s/s'],
      ['−1.758 s / -69.7%', '+12 / +3.0%', '+179.407 ms'],
    ]) {
      const numbers = column.map(parseVal)
      numbers.forEach((n, i) => assert.ok(i ? n > numbers[i - 1] : !Number.isNaN(n), column.join(' | ')))
    }
    for (const text of ['—', '-', '', '0/0', '2→4', '15 wakeups within 1 ms', '3× response', 'Task 1']) {
      assert.ok(Number.isNaN(parseVal(text)), text)
    }
  })

  it('names a CSV file after the heading only', () => {
    // The summary also holds the "Copy link" button.
    assert.ok(HTML_REPORT_INTERACTIVE_SCRIPT.includes("card.querySelector('summary h2')"))
    assert.match(
      htmlApplyCollapsibleToc('<!--TOC-->\n<section class="report-card"><h2>Response Time</h2><p>x</p></section>'),
      /<summary><h2>Response Time<\/h2><\/summary>/)
  })
})
