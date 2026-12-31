import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
  aiFileStamp,
  formatAiConversationHtml,
  formatAiConversationMarkdown,
  formatAiConversationText,
  formatAiMessageHtml,
  markdownToSafeHtml,
  askAiSelectionCanAsk,
  askAiSelectionMenuLabel,
} from '../src/utils/aiMarkdown.js'

describe('aiMarkdown', () => {
  it('renders adjacent emphasis with different markers', () => {
    assert.equal(markdownToSafeHtml('*a*_b_*c*'), '<p><em>a</em><em>b</em><em>c</em></p>')
  })

  it('keeps underscores that belong to a name', () => {
    assert.equal(
      markdownToSafeHtml('Sensor_Task_A, foo__bar__baz _x_ (_y_)'),
      '<p>Sensor_Task_A, foo__bar__baz <em>x</em> (<em>y</em>)</p>',
    )
    assert.equal(
      markdownToSafeHtml('*a*_b_*c* ___d___ __e__ ***f***'),
      '<p><em>a</em><em>b</em><em>c</em> <strong><em>d</em></strong> <strong>e</strong> <strong><em>f</strong></em></p>',
    )
  })

  it('reads the marks around code and task names', () => {
    const line = text => markdownToSafeHtml(text).slice('<p>'.length, -'</p>'.length)
    // Bold that begins before a name in backticks and ends after it.
    assert.equal(
      line('**`Low[1]`** waits for **`High[2]`** here'),
      '<strong><code>Low[1]</code></strong> waits for <strong><code>High[2]</code></strong> here',
    )
    assert.equal(line('**Task `Low[1]` blocked**'), '<strong>Task <code>Low[1]</code> blocked</strong>')
    assert.equal(line('`a ** b` and `c ** d`'), '<code>a ** b</code> and <code>c ** d</code>')
    // A star is a mark only at the edge of a word.
    for (const plain of ['Load = 3 * 4 * 5 us', '3*4*5', 'vTask* and xQueue* calls', 'vTask*, xQueue*',
      'configUSE_*/configMAX_*', '(prvTask_*, xTask_*)', '*_Handler/*_Task', 'x_*Foo and y_*']) {
      assert.equal(line(plain), plain)
    }
    assert.equal(line('an *important* one, *two words*'), 'an <em>important</em> one, <em>two words</em>')
    assert.equal(line('這是*重要*的'), '這是<em>重要</em>的')
    // A link's text may hold a task's [id], or code.
    assert.equal(
      line('[Open Core Migrations → CS[7]](btfstats:section/migrations)'),
      '<a href="btfstats:section/migrations">Open Core Migrations → CS[7]</a>',
    )
    assert.ok(line('[Low[266]](btfhighlight:Low%5B266%5D)').includes('>Low[266]</a>'))
    assert.equal(
      line('CS[7]: see [`jump:5`](btfjump:time/5)'),
      'CS[7]: see <a href="btfjump:time/5"><code>jump:5</code></a>',
    )
    assert.equal(line('[x](http://h/`a`)'), '[x](http://h/<code>a</code>)')
    assert.equal(line('a\0MD0\0 `b`'), 'aMD0 <code>b</code>')
  })

  it('renders a fold that is written on one line', () => {
    const folds = text => markdownToSafeHtml(text).replace(/ class="[^"]*"/g, '')
    assert.equal(
      folds('<details><summary>Why</summary>The key fact</details>\n\nEnd'),
      '<details><summary>Why</summary><div><p>The key fact</p></div></details><p>End</p>',
    )
    assert.equal(
      folds('<details><summary>open it</summary>\n\nBody\nlast</details> End'),
      '<details><summary>open it</summary><div><p>Body<br>last</p></div></details><p>End</p>',
    )
    // Tags that are quoted do not count.
    assert.ok(folds('<details open><summary>S</summary>\nThe `</details>` tag\n</details>')
      .includes('<code>&lt;/details&gt;</code> tag'))
    assert.equal(
      folds('<details><summary>S</summary>\n```\na <details>x</details>\n```\n</details>\nEnd'),
      '<details><summary>S</summary><div><pre><code>a &lt;details&gt;x&lt;/details&gt;</code></pre></div></details><p>End</p>',
    )
  })

  it('renders headings, lists, bold, code, and jump links', () => {
    const html = markdownToSafeHtml(
      '## Title\n\n'
      + 'See **bold** and `code`, then jump:42.\n\n'
      + '- item one\n'
      + '- item two\n\n'
      + '```\nraw <tag>\n```\n',
    )
    assert.match(html, /<h2>/)
    assert.match(html, /<strong>bold<\/strong>/)
    assert.match(html, /<code>code<\/code>/)
    assert.match(html, /href="btfjump:time\/42"/)
    assert.match(html, /<ul>/)
    assert.match(html, /&lt;tag&gt;/)
    assert.equal(html.includes('<tag>'), false)
  })

  it('promotes backtick-wrapped jump tokens to links', () => {
    const html = markdownToSafeHtml('關注 `jump:1501325` 附近')
    assert.match(html, /href="btfjump:time\/1501325"/)
    assert.match(html, /class="ai-jump"/)
    assert.equal(html.includes('<code>jump:1501325</code>'), false)
  })

  it('renders unfenced graph LR as a mermaid diagram', () => {
    const html = markdownToSafeHtml(
      '任務遷移流向圖\n\n'
      + 'graph LR\n'
      + '  Core_X[Core X] -- 595 migrations --> Core_Y[Core Y]\n',
    )
    assert.match(html, /ai-mermaid/)
    assert.match(html, /任務遷移流向圖/)
    assert.equal(html.includes('graph LR<br>'), false)
  })

  it('preserves source numbers when ordered lists are interrupted', () => {
    // Same shape as models often emit: 1. title, prose, bullet, then 2./3.
    const html = markdownToSafeHtml(
      '1. **First issue**\n\n'
      + 'Details about thrashing.\n\n'
      + '- **Open:** Migration Heatmap\n\n'
      + '2. **Second issue**\n\n'
      + 'Priority inversion risk.\n\n'
      + '3. **Third issue**\n',
    )
    assert.match(html, /<ol><li><strong>First issue<\/strong><\/li><\/ol>/)
    assert.match(html, /<ol start="2"><li><strong>Second issue<\/strong><\/li><\/ol>/)
    assert.match(html, /<ol start="3"><li><strong>Third issue<\/strong><\/li><\/ol>/)
    assert.match(html, /<ul><li><strong>Open:<\/strong> Migration Heatmap<\/li><\/ul>/)
  })

  it('opens external links in a new tab, keeps jump links in place', () => {
    const html = markdownToSafeHtml('See [docs](https://example.com/a) and [t](btfjump:42).')
    assert.match(html, /<a href="https:\/\/example\.com\/a" target="_blank" rel="noopener noreferrer">/)
    assert.match(html, /<a href="btfjump:42">/)
    assert.equal(/<a href="btfjump:42"[^>]*target=/.test(html), false)
  })

  it('escapes raw HTML', () => {
    const html = markdownToSafeHtml('<script>alert(1)</script>')
    assert.match(html, /&lt;script&gt;/)
    assert.equal(html.includes('<script>'), false)
  })

  it('renders GFM pipe tables as HTML tables', () => {
    const html = markdownToSafeHtml(
      '| Task | CPU% |\n'
      + '| --- | ---: |\n'
      + '| Idle | 40 |\n'
      + '| CS[1] | jump:1000 |\n',
    )
    assert.match(html, /class="ai-md-table"/)
    assert.match(html, /<thead>/)
    assert.match(html, /Idle/)
    assert.match(html, /href="btfjump:time\/1000"/)
    assert.match(html, /align="right"/)
    assert.match(html, /background:#243044/)
    assert.equal(html.includes('| Task |'), false)
  })

  it('sanitizes HTML tables copied into the reply', () => {
    const html = markdownToSafeHtml(
      '<table><tr><th onclick="x()">A</th></tr>'
      + '<tr><td><script>alert(1)</script>ok</td></tr></table>',
    )
    assert.match(html, /class="ai-md-table"/)
    assert.match(html, />ok</)
    assert.equal(html.includes('<script>'), false)
    assert.equal(html.includes('onclick'), false)
    assert.equal(html.includes('alert(1)'), false)
  })

  it('formats assistant as markdown and user as plain', () => {
    const asst = formatAiMessageHtml('assistant', '**ok**')
    assert.match(asst, /<strong>ok<\/strong>/)
    const user = formatAiMessageHtml('user', '**ok**\nline')
    assert.match(user, /\*\*ok\*\*/)
    assert.match(user, /<br>/)
  })
})

describe('ai conversation export', () => {
  const entries = [
    { role: 'user', content: 'Why is CS[22] late?' },
    { role: 'assistant', content: '## Answer\n\nIt migrates at jump:1805000.' },
  ]
  const when = new Date(2026, 7, 8, 8, 41, 2)

  it('writes markdown with roles and original text', () => {
    const md = formatAiConversationMarkdown(entries, when)
    assert.match(md, /^# BTFViewer — AI Conversation/)
    assert.match(md, /_Saved 2026-08-08 08:41:02_/)
    assert.match(md, /## Your prompt\n\nWhy is CS\[22\] late\?/)
    assert.match(md, /## AI Assistant\n\n## Answer\n\nIt migrates at jump:1805000\./)
    assert.equal(md.endsWith('\n'), true)
  })

  it('writes plain text without markup', () => {
    const txt = formatAiConversationText(entries, when)
    assert.match(txt, /Your prompt:\nWhy is CS\[22\] late\?/)
    assert.match(txt, /AI Assistant:\n## Answer\n\nIt migrates at jump:1805000\./)
    assert.equal(txt.includes('<'), false)
  })

  it('writes standalone html with rendered markdown', () => {
    const html = formatAiConversationHtml(entries, when)
    assert.match(html, /^<!DOCTYPE html>/)
    assert.match(html, /<title>BTFViewer — AI Conversation<\/title>/)
    assert.match(html, /class="report-head"/)
    assert.match(html, /class="brand-icon"/)
    assert.match(html, /fill="#1C3A6E"/)
    assert.match(html, />BTFViewer</)
    assert.match(html, /<h2>Answer<\/h2>/)
    assert.match(html, /href="btfjump:time\/1805000"/)
    assert.match(html, /<section class="msg user"><h3>Your prompt<\/h3>/)
    assert.match(html, /<section class="msg assistant"><h3>AI Assistant<\/h3>/)
  })

  it('export html uses light table cell styles', () => {
    const html = formatAiConversationHtml([{
      role: 'assistant',
      content: '| Check | Status |\n| --- | --- |\n| Timeline | Observed |\n',
    }], when)
    assert.match(html, /class="ai-md-table"/)
    assert.match(html, /background:#E8EEF4/)
    assert.match(html, /background:#FFFFFF/)
    assert.doesNotMatch(html, /background:#243044/)
    assert.doesNotMatch(html, /background:#1a2230/)
  })

  it('evidence html export has fold hierarchy css and expand-all button', () => {
    const md = [
      '**Verdict:** Suspected',
      '',
      '<details class="ai-ev-fold ai-ev-fold-l1">',
      '<summary>Investigation details</summary>',
      '',
      '<details class="ai-ev-fold ai-ev-fold-l2">',
      '<summary>Tools used · 1</summary>',
      '',
      '- search_timeline: locate',
      '',
      '</details>',
      '',
      '</details>',
    ].join('\n')
    const html = formatAiConversationHtml([{ role: 'evidence', content: md }], when)
    assert.match(html, /ai-ev-fold-l1/)
    assert.match(html, /ai-ev-fold-l2/)
    assert.match(html, /details\.ai-ev-fold-l1 > summary/)
    assert.match(html, /font-size: 12px/)
    assert.match(html, /details\.ai-ev-fold-l2 > summary/)
    assert.match(html, /font-size: 11px/)
    assert.match(html, /<button type="button" class="ai-ev-panel-toggle"/)
    assert.match(html, /data-expand="Expand all"/)
    assert.match(html, /data-collapse="Collapse all"/)
    assert.match(html, /querySelectorAll\('\.msg\.evidence \.ai-ev-panel-toggle'\)/)
  })

  it('html export keeps mermaid SVG without the chat zoom wrapper', () => {
    const html = formatAiConversationHtml([{
      role: 'assistant',
      content: '```mermaid\ngraph LR\n  C0[Core_0] --> C1[Core_1]\n```',
    }], when)
    assert.match(html, /<svg/)
    assert.doesNotMatch(html, /#mermaid-zoom/)
    assert.doesNotMatch(html, /ai-mermaid-zoom/)
  })

  it('exports tool cards with summarised labels', () => {
    const withTools = [{
      role: 'assistant',
      content: 'Placing cursors.',
      tools: [{
        name: 'set_cursors',
        arguments: { timestamps: [10, 20] },
        status: 'pending',
      }],
    }]
    const md = formatAiConversationMarkdown(withTools, when)
    assert.match(md, /set_cursors|cursors/)
    assert.doesNotMatch(md, /^- ⚡ set_cursors \(pending\)$/m)
    const html = formatAiConversationHtml(withTools, when)
    assert.match(html, /ai-tool-card/)
    assert.match(html, /pending/)
  })

  it('builds a sortable file stamp', () => {
    assert.equal(aiFileStamp(when), '20260808-084102')
  })

  it('formats Ask AI context-menu labels like Chrome search', () => {
    assert.equal(askAiSelectionMenuLabel(''), 'Ask AI…')
    assert.equal(askAiSelectionMenuLabel('hello'), 'Ask AI…')
    assert.equal(askAiSelectionMenuLabel('Low[266]'), 'Ask AI…')
    assert.equal(askAiSelectionCanAsk(''), false)
    assert.equal(askAiSelectionCanAsk('hello'), false)
    assert.equal(askAiSelectionCanAsk('Low[266]'), false)
    assert.equal(askAiSelectionCanAsk('優化'), false)
    assert.equal(askAiSelectionCanAsk('Why is Low[266] blocked?'), true)
    assert.equal(askAiSelectionCanAsk('Mutex Blocking'), true)
    assert.equal(askAiSelectionCanAsk('若需進一步優化'), true)
    const longZh = (
      '若需進一步優化，建議檢視該任務在系統全域範圍內的 Mutex Blocking '
      + '統計資料，以找出導致反轉的具體臨界區間（Critical Section）'
    )
    const collapsed = longZh.trim().split(/\s+/).join(' ')
    assert.equal(
      askAiSelectionMenuLabel(longZh),
      `Ask AI (${collapsed.slice(0, 28)}...)`,
    )
    assert.ok(askAiSelectionMenuLabel(longZh).startsWith('Ask AI (若需進一步優化，建議檢視'))
    assert.equal(askAiSelectionMenuLabel('  Why   is\nLow[266]  '), 'Ask AI (Why is Low[266])')
  })
})
