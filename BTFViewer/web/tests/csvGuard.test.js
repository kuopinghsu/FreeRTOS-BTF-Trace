/** Names and notes that a spreadsheet would run as formulas. */
import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { buildAiReportCsv } from '../src/utils/aiTools.js'
import { csvGuard, csvUnguard } from '../src/utils/csvGuard.js'
import { HTML_REPORT_INTERACTIVE_SCRIPT } from '../src/utils/htmlReport.js'
import { marksFromCsv, marksToCsv } from '../src/utils/marksCsv.js'

const FORMULA = '=HYPERLINK("http://x.test","open")'

describe('formulas in CSV files', () => {
  it('guards text only', () => {
    assert.deepEqual(['=1', '+1', '-1', '@a', '\tx', 'a=1', '', -5].map(csvGuard),
      ["'=1", "'+1", "'-1", "'@a", "'\tx", 'a=1', '', -5])
    assert.deepEqual(["'=1", "'a'", "it's", '=1', ''].map(csvUnguard), ['=1', "'a'", "it's", '=1', ''])
  })

  it('keeps marks as they were after a round trip', () => {
    const labels = [FORMULA, '-5', "'quoted'", "it's"]
    const marks = labels.map((label, i) => ({ type: 'bookmark', ns: i - 1, label }))
    marks.push({ type: 'measurement', ns: 5, end: 9, label: '@m', row: '=row' })
    const csv = marksToCsv(marks, 'ns', 3)
    assert.doesNotMatch(csv, /(^|,)"[=@]/m)
    assert.deepEqual(marksFromCsv(csv, 'ns'), marks)
  })

  it('guards the AI report', () => {
    assert.match(buildAiReportCsv({ findings: FORMULA }), /finding,1,"'=HYPERLINK/)
  })

  it('guards the CSV button of a report page', () => {
    const source = /function esc\(v\) \{[\s\S]*?\n {6}\}/.exec(HTML_REPORT_INTERACTIVE_SCRIPT)[0]
    const esc = new Function(`${source}; return esc`)()
    assert.equal(esc(FORMULA), '"\'=HYPERLINK(""http://x.test"",""open"")"')
    assert.deepEqual(['-1+1', '@a', '-3.5%', '+12', '-1.5 ms', 'a'].map(esc),
      ["'-1+1", "'@a", '-3.5%', '+12', "'-1.5 ms", 'a'])
  })
})
