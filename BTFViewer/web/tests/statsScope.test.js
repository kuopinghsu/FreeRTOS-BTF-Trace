/** Statistics between the cursors, and the level of the TICK health. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { computeStatsTables, segIndicesMapFromTrace } from '../src/parser/statsCompute.js'
import { finalizeAndEnrich } from '../src/parser/tracePack.js'
import { decompressBtfBytes } from '../src/utils/btfLoad.js'
import { isIdleTaskName, parseTaskName, taskDisplayName } from '../src/utils/colors.js'
import { roundHalfEven } from '../src/utils/numericFormat.js'
import { segOpenAtEnd } from '../src/utils/statsAnalysis.js'
import { segFullyInRange, segOverlapNs } from '../src/utils/statsRange.js'
import { tickHealthReport, tickHealthSeverity } from '../src/utils/tickHealth.js'
import { formatTime } from '../src/utils/timeFormat.js'
import { buildWorkflowAnalysisFindings, collectTraceAnalysisFindings } from '../src/utils/workflowAnalysis.js'

const panel = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')

/** _execSliceRowsForReport of the panel, with what it uses. */
function reportRows(...args) {
  const code = ['_summarizeSamplesReport', '_execSliceRowsForReport']
    .map(name => new RegExp(`^function ${name}\\([\\s\\S]*?^}$`, 'm').exec(panel)[0]).join('\n')
  const scope = {
    formatTime, roundHalfEven, parseTaskName, isIdleTaskName, taskDisplayName,
    segFullyInRange, segOverlapNs, segOpenAtEnd,
  }
  return new Function(...Object.keys(scope), `${code}\nreturn _execSliceRowsForReport`)(...Object.values(scope))(...args)
}

describe('CPU% of Execution Time Per Slice', () => {
  it('counts the slices that the range cuts', async () => {
    const file = new URL('../../../tracedata/example-2cores.btf.gz', import.meta.url)
    const trace = finalizeAndEnrich(await parseBtf(
      decompressBtfBytes(new Uint8Array(readFileSync(file)), 'example-2cores.btf.gz')))
    const lo = 1102493
    const hi = 1103087
    const { exec, taskCpuNs } = computeStatsTables(trace.segStore, {
      tasks: trace.tasks, taskRepr: trace.taskRepr, segIndicesByMk: segIndicesMapFromTrace(trace),
      lo, hi, totalNs: hi - lo, openAtEndTasks: trace.openAtEndTasks, timeMax: trace.timeMax,
    })
    const top = new Map(taskCpuNs.map(([mk, ns]) => [mk, 100 * ns / (hi - lo)]))
    for (const rows of [exec, reportRows(trace, { lo, hi })]) {
      assert.ok(rows.length)
      for (const row of rows) assert.ok(Math.abs(row.cpuPct - top.get(row.mk)) < 1e-9, row.name)
      assert.equal(rows.find(r => r.name === 'SM[31]').cpuPct.toFixed(1), '55.2')
      const shares = rows.map(r => r.cpuPct)
      assert.deepEqual(shares, [...shares].sort((a, b) => b - a))
    }
    const finding = collectTraceAnalysisFindings(trace, lo, hi).find(f => f.id === 'top_cpu')
    assert.match(finding.text, /SM\[31\] \(55\.2%\)/)
  })
})

describe('CRITICAL TICK health', () => {
  it('is an error in the findings and in the report, but a warning in a tickless trace', async () => {
    const lines = ['#timeScale us', '0,Core_0,0,T,A[1],0,resume,']
    for (let i = 0; i < 30; i++) lines.push(`${i * 1000 + (i > 20 ? 20000 : 0)},Core_0,0,STI,TICK,0,trigger,`)
    lines.push('60000,Core_0,0,T,A[1],0,preempt,', '')
    const trace = finalizeAndEnrich(await parseBtf(lines.join('\n')))
    const ofTick = findings => findings.find(f => f.id === 'tick_health')
    // The one long gap makes this trace TICKLESS.
    const tickless = ofTick(collectTraceAnalysisFindings(trace))
    assert.deepEqual([tickless.title, tickless.severity], ['Trace Health (TICK) = CRITICAL', 'warning'])
    assert.match(tickless.text, /^Mode=TICKLESS, .* Long gaps are normal while a tickless system idles; investigate those in which tasks ran\.$/)
    const tick = ofTick(buildWorkflowAnalysisFindings({ tick: { ...tickHealthReport(trace), isTickless: false } }))
    assert.deepEqual([tick.title, tick.severity], ['Trace Health (TICK) = CRITICAL', 'error'])
    assert.match(tick.text, /^Mode=TICK, .* Investigate large TICK gaps and long slices\.$/)

    const code = /const tickHealthKind = (.*)\n/.exec(panel)[1]
    const kind = (health, isTickless = false) => new Function('tick', 'tickHealthSeverity', `return ${code}`)(
      { tickCount: 3, health, isTickless }, tickHealthSeverity)
    assert.deepEqual(['critical', 'warning', 'good'].map(h => kind(h)), ['error', 'warn', 'ok'])
    assert.equal(kind('critical', true), 'warn')
  })

  it('has the colour of a warning in the panel of a tickless trace', () => {
    const code = /:class="('health-' \+ \(tickHealthSeverity.*)"\n/.exec(panel)[1]
    const cls = (health, isTickless) => new Function('tickHealth', 'tickHealthSeverity', `return ${code}`)(
      { tickCount: 3, health, isTickless }, tickHealthSeverity)
    assert.equal(cls('critical', true), 'health-warning')
    assert.equal(cls('critical', false), 'health-critical')
    assert.equal(cls('good', false), 'health-good')
  })
})
