/**
 * Analysis Findings for Statistics HTML export and toolbar dialog
 * (parity with desktop _build_workflow_analysis_findings).
 */

import { toFixedEven } from './numericFormat.js'
import { formatTime } from './timeFormat.js'
import { parseTaskName, taskDisplayName, isIdleTaskName, taskReprGet } from './colors.js'
import { segFullyInRange, segOverlapNs, segOverlapsRange } from './statsRange.js'
import { blockingTimeSamples, segOpenAtEnd } from './statsAnalysis.js'
import { migrationRows, buildCorePairRows } from './migrationAnalysis.js'
import { priorityStatsRows } from './priorityAnalysis.js'
import { syncObjectStatsRows, syncObjectIssueRows } from './syncObjectAnalysis.js'
import { tickHealthReport, tickHealthSeverity } from './tickHealth.js'
import { formatInterruptLatencyNs, formatInterruptLatencyRejected, interruptLatencyRejectedCount, interruptLatencyRows, interruptLatencySummary } from './irqLatency.js'
import { computeDeadlineViolations } from './deadlineAnalysis.js'
import loadBalanceMetrics from './loadBalanceGauge.js'
import {
  appendMigrationBurstAnomaly,
  appendWcetAnomalyFinding,
  enrichFindingsWithIds,
} from './aiInvestigation.js'
import { htmlFindingCards } from './statsHtmlReport.js'
import { formatTriageAuditText } from './findingsTriage.js'

const FINDING_CAP = 5

const _LABEL_UNIT_NS = { ns: 1, 'µs': 1e3, us: 1e3, ms: 1e6, s: 1e9 }

/** Formatted duration label ("109.744 ms") → nanoseconds, for numeric sorting.
 *  Mirrors desktop `_time_label_sort_key`. */
function timeLabelToNs(text) {
  const s = String(text ?? '').trim()
  if (!s || s === '-' || s === '—') return -1
  const parts = s.split(/\s+/)
  const val = parseFloat(parts[0])
  if (!Number.isFinite(val)) return 0
  return parts.length < 2 ? val : val * (_LABEL_UNIT_NS[parts[1]] ?? 1)
}
const LOAD_SIGMA_WARN = 30.0
const LOAD_SCORE_WARN = 70.0
const LOAD_SCORE_OK = 85.0
const THRASH_PING_MIN = 3
const THRASH_RATE_PER_S = 1.0
const THRASH_MIG_MIN = 10
const PAIR_BOUNCE_PCT = 25.0
const PAIR_COUNT_MIN = 5
const WCET_MAX_AVG_RATIO = 5.0
const MIG_BURST_RATE = 10.0

/**
 * Analysis Finding id -> Statistics section id (Step-1 item 7: non-AI
 * "Investigate" routes straight to the relevant Statistics section instead
 * of requiring the AI Assistant).
 */
export const FINDING_SECTION_MAP = Object.freeze({
  load_imbalance: 'cores',
  load_balance_ok: 'cores',
  load_balance_moderate: 'cores',
  top_cpu: 'tasks',
  exec_max: 'exec',
  blocking: 'block',
  priority_inversion: 'priority',
  thrashing: 'migrations',
  hot_pairs: 'core_pairs',
  deadlines: 'deadline',
  tick_health: 'health',
  missed_ticks: 'health',
  irq_latency: 'irq_latency',
  sync_bounce: 'sync',
  sync_issues: 'sync',
  migration_burst_anomaly: 'migrations',
  wcet_anomaly: 'exec',
})

function finding(severity, title, text, extra = {}) {
  return {
    severity,
    title,
    text,
    id: extra.id || '',
    // Stable, report-independent rule identity (id is slugged per report).
    rule_id: extra.id || '',
    task: extra.task || '',
    evidence: extra.evidence || [],
    impact: extra.impact || '',
    inspect: extra.inspect || '',
    inspect_href: extra.inspect_href || extra.inspectHref || '',
    confidence: extra.confidence || '',
    evidence_text: extra.evidence_text || extra.evidenceText || '',
    comparison_basis: extra.comparison_basis || '',
    measured_values: extra.measured_values || [],
    limitations: extra.limitations || [],
  }
}

/**
 * @returns {{severity: string, title: string, text: string}[]}
 */
export function buildWorkflowAnalysisFindings({
  coreRows = [],
  execRows = [],
  blockRows = [],
  migRows = [],
  pairRows = [],
  priorityRows = [],
  syncRows = [],
  syncIssues = [],
  tick = null,
  deadlineViols = null,
  timeScale = 'ns',
  irqLatencyRows = [],
  irqLatencyRejected = 0,
} = {}) {
  const findings = []

  const pcts = coreRows.map(r => (typeof r === 'object' ? r.pct : r[1])).filter(v => v != null)
  const lb = loadBalanceMetrics(pcts)
  if (lb) {
    const score = lb.score
    const gini = lb.gini
    const sigma = lb.stddev
    const metrics = `Load Balance Score ${score.toFixed(0)}% (σ=${sigma.toFixed(1)}%, G=${gini.toFixed(3)})`
    const lbMv = [
      { name: 'Load Balance Score', value: Math.round(score * 10) / 10, unit: '%', sample_count: pcts.length },
      { name: 'σ', value: Math.round(sigma * 10) / 10, unit: '%', threshold: LOAD_SIGMA_WARN },
      { name: 'G', value: Math.round(gini * 1000) / 1000, unit: '' },
    ]
    if (score < LOAD_SCORE_WARN || sigma > LOAD_SIGMA_WARN) {
      findings.push(finding(
        'warning',
        'Load imbalance across cores',
        `${metrics}. Uneven core placement — check Core Affinity and Core Migrations.`,
        {
          id: 'load_imbalance',
          impact: 'Uneven utilization can hide a hot core even when average load looks fine.',
          inspect: 'Core Utilization (excl. IDLE/TICK)',
          confidence: 'High — derived from measured core utilization',
          evidence_text: metrics,
          comparison_basis: `Load Balance Score < ${LOAD_SCORE_WARN.toFixed(0)}% or σ > ${LOAD_SIGMA_WARN.toFixed(0)}%`,
          measured_values: lbMv,
        },
      ))
    } else if (score >= LOAD_SCORE_OK) {
      findings.push(finding(
        'info',
        'Core Utilization balance',
        `${metrics} — cores look reasonably balanced. A high score means even distribution, not healthy utilization.`,
        {
          id: 'load_balance_ok',
          inspect: 'Core Utilization (excl. IDLE/TICK)',
          confidence: 'High — derived from measured core utilization',
          evidence_text: metrics,
        },
      ))
    } else {
      findings.push(finding(
        'info',
        'Core Utilization balance',
        `${metrics} — moderate spread; review Core Utilization if the workload is expected to be even.`,
        {
          id: 'load_balance_moderate',
          inspect: 'Core Utilization (excl. IDLE/TICK)',
          confidence: 'High — derived from measured core utilization',
          evidence_text: metrics,
        },
      ))
    }
  }

  if (execRows.length) {
    const top = [...execRows]
      .sort((a, b) => (b.cpuPct ?? 0) - (a.cpuPct ?? 0))
      .slice(0, FINDING_CAP)
    const names = top.map(r => `${r.name} (${(r.cpuPct ?? 0).toFixed(1)}%)`).join(', ')
    findings.push(finding(
      'info',
      'Highest CPU consumers',
      `Largest share of active CPU time: ${names}. High CPU share is not the same as a long worst-case slice.`,
      {
        id: 'top_cpu',
        inspect: 'Top Tasks by CPU (excl. IDLE/TICK)',
        confidence: 'High — measured CPU share',
        evidence_text: names,
      },
    ))
    const maxKey = r => (Number.isFinite(r.maxNs) ? r.maxNs : timeLabelToNs(r.max))
    const byMax = [...execRows].sort((a, b) => maxKey(b) - maxKey(a))
    const maxNames = byMax.slice(0, FINDING_CAP).map(r => `${r.name} (Max ${r.max})`).join(', ')
    if (maxNames) {
      findings.push(finding(
        'info',
        'Largest execution-time maxima',
        `Longest observed slices: ${maxNames}. See Execution Time Per Slice for the maximum observed slice. These are observed maxima, not proven WCET.`,
        {
          id: 'exec_max',
          inspect: 'Execution Time Per Slice',
          confidence: 'High — measured slice durations',
          evidence_text: maxNames,
        },
      ))
    }
  }

  if (blockRows.length) {
    const topB = [...blockRows]
      .sort((a, b) => (b.runs ?? 0) - (a.runs ?? 0) || String(a.name).localeCompare(String(b.name)))
      .slice(0, FINDING_CAP)
    const names = topB.map(r => `${r.name} (n=${r.runs}, Max ${r.max})`).join(', ')
    findings.push(finding(
      topB[0]?.runs >= 20 ? 'warning' : 'info',
      'Off-CPU / scheduling-delay candidates',
      `Tasks with the most off-CPU gaps: ${names}. Cross-check Preemption Chain and Mutex/Semaphore. Off-CPU time is not necessarily resource blocking.`,
      {
        id: 'blocking',
        inspect: 'Off-CPU Gap',
        confidence: 'Medium — measured gaps, mixed causes',
        evidence_text: names,
        impact: 'Long or frequent off-CPU gaps delay the next resume.',
      },
    ))
  }

  const invRows = (priorityRows || []).filter(r => String(r.pattern || '').includes('L/M/H'))
  if (invRows.length) {
    const names = invRows.slice(0, FINDING_CAP).map(r => r.label || r.name).join(', ')
    findings.push(finding(
      'warning',
      'Priority inversion (L/M/H) suspected',
      `Tasks with L/M/H pattern: ${names}. Inspect Priority Inheritance boost episodes and the holding mutex.`,
      { id: 'priority_inversion' },
    ))
  }

  const thrash = []
  const thrashNames = new Set()
  const burstRows = []
  for (const r of migRows || []) {
    const nMig = r.migrations ?? 0
    const ping = r.pingPong ?? 0
    const ratePerS = r.ratePerS ?? -1
    const dwellTu = r.avgDwellTu ?? -1
    const primaryPct = r.primaryPct ?? 100
    const coreCount = r.coreCount ?? 0
    const hot = (
      ping >= THRASH_PING_MIN
      || (ratePerS >= THRASH_RATE_PER_S && nMig >= THRASH_MIG_MIN)
      || (nMig >= THRASH_MIG_MIN && dwellTu > 0 && primaryPct < 55 && coreCount >= 2)
    )
    if (hot) {
      thrashNames.add(r.name)
      thrash.push(
        `${r.name} (Migr=${nMig}, Rate=${r.migrRate}, Dwell=${r.avgDwell}, Ping=${ping})`,
      )
    }
    if (Number.isFinite(ratePerS)) burstRows.push([r.name, ratePerS, nMig])
  }
  if (thrash.length) {
    findings.push(finding(
      'warning',
      'Excessive core migration',
      `High migration rate, short dwell, and/or ping-pong detected: ${thrash.slice(0, FINDING_CAP).join('; ')}. See Core Migrations and Core-Pair Migration Summary.`,
      {
        id: 'thrashing',
        inspect: 'Core Migrations',
        confidence: 'Medium — heuristic threshold',
        evidence_text: thrash.slice(0, FINDING_CAP).join('; '),
        impact: 'May increase cache misses and scheduling overhead.',
      },
    ))
  }

  const hotPairs = []
  for (const r of pairRows || []) {
    const cnt = r.count ?? 0
    const bnc = r.bounces ?? r.bounceCount ?? 0
    const bouncePct = r.bouncePct != null ? r.bouncePct : (cnt ? 100 * bnc / cnt : 0)
    const avgGapNs = r.avgGapNs ?? 0
    if (cnt >= PAIR_COUNT_MIN && bouncePct >= PAIR_BOUNCE_PCT) {
      hotPairs.push(
        `${r.fromCore}→${r.toCore} (Count=${cnt}, Bounce=${toFixedEven(bouncePct, 0)}%, AvgGap=${avgGapNs ? formatTime(avgGapNs, timeScale) : '—'})`,
      )
    } else if (cnt >= Math.max(PAIR_COUNT_MIN * 2, 20) && !thrash.length) {
      hotPairs.push(`${r.fromCore}→${r.toCore} (Count=${cnt})`)
    }
  }
  if (hotPairs.length) {
    findings.push(finding(
      'warning',
      'Hot core-pair migration traffic',
      `Directed pairs with heavy traffic and/or lock-bounce share: ${hotPairs.slice(0, FINDING_CAP).join('; ')}.`,
      { id: 'hot_pairs' },
    ))
  }

  if (deadlineViols) {
    const sv = deadlineViols.sliceViolations || deadlineViols.slice_violations || []
    const cv = deadlineViols.cpuViolations || deadlineViols.cpu_violations || []
    if (sv.length || cv.length) {
      const parts = []
      if (sv.length) parts.push(`${sv.length} slice deadline violation(s)`)
      if (cv.length) parts.push(`${cv.length} CPU budget violation(s)`)
      findings.push(finding(
        'error',
        'Deadline / CPU budget breaches',
        `${parts.join(', ')} in scope. See Deadlines / CPU budget tables below.`,
        {
          id: 'deadlines',
          inspect: 'Deadlines / CPU budget',
          confidence: 'High — compared with configured limits',
          evidence_text: parts.join(', '),
        },
      ))
    }
  }

  if (tick?.tickCount) {
    const health = String(tick.health || '').toLowerCase()
    const missed = tick.missedTicksEstimate ?? tick.missed_estimate ?? 0
    if (health && health !== 'good') {
      const advice = tick.isTickless
        ? 'Long gaps are normal while a tickless system idles; investigate those in which tasks ran.'
        : 'Investigate large TICK gaps and long slices.'
      findings.push(finding(
        tickHealthSeverity(tick),
        `Trace Health (TICK) = ${health.toUpperCase()}`,
        `Mode=${tick.isTickless ? 'TICKLESS' : 'TICK'}, CV=${((tick.tickCv || 0) * 100).toFixed(2)}%, missed≈${missed}. ${advice}`,
        {
          id: 'tick_health',
          inspect: 'Trace Health (TICK)',
          confidence: 'High — measured TICK intervals',
          comparison_basis: 'TICK interval CV / large gaps vs the nominal period',
          measured_values: [
            { name: 'CV', value: Math.round((tick.tickCv || 0) * 100 * 100) / 100, unit: '%' },
            { name: 'missed', value: missed, unit: '', sample_count: tick.tickCount || 0 },
          ],
        },
      ))
    } else if (missed > 0) {
      findings.push(finding(
        'warning',
        'Estimated missed ticks',
        `About ${missed} missed tick(s) estimated from large gaps. See Trace Health (TICK) large-gap table.`,
        { id: 'missed_ticks' },
      ))
    }
  }

  const irqSummary = interruptLatencySummary(irqLatencyRows)
  const irqRejected = Number(irqLatencyRejected) || 0
  const irqRejectedNote = formatInterruptLatencyRejected(irqRejected)
  if (irqSummary) {
    const tail = irqSummary.worstMaxNs >= 1_000_000 || irqSummary.worstP99Ns >= 100_000
    const irqText = `${irqSummary.samples} sample(s) across ${irqSummary.groups} core/IRQ group(s). Worst is ${irqSummary.worstCore} IRQ ${irqSummary.worstIrq}: p99=${formatInterruptLatencyNs(irqSummary.worstP99Ns)}, max=${formatInterruptLatencyNs(irqSummary.worstMaxNs)}, jitter=${formatInterruptLatencyNs(irqSummary.worstJitterNs)}. This is deadline-to-handler lateness, including interrupt masking. The STI marker is the later trace-write time. See Interrupt Latency.`
      + (irqRejectedNote ? ` ${irqRejectedNote}` : '')
    findings.push(finding(
      (tail || irqRejected) ? 'warning' : 'info',
      tail ? 'Interrupt latency tail' : 'Interrupt latency samples',
      irqText,
      {
        id: 'irq_latency',
        inspect: 'Interrupt Latency',
        confidence: irqRejected
          ? 'Medium — some interrupt_latency notes were excluded'
          : 'High — measured from interrupt_latency STI notes',
        comparison_basis: 'observed p99/max vs 100 us / 1 ms heuristic; not a guaranteed interrupt-latency bound',
        measured_values: [
          { name: 'samples', value: irqSummary.samples, unit: '' },
          { name: 'rejected', value: irqRejected, unit: '' },
          { name: 'p99', value: Math.round(irqSummary.worstP99Ns * 10) / 10, unit: 'ns' },
          { name: 'max', value: Math.round(irqSummary.worstMaxNs * 10) / 10, unit: 'ns', sample_count: irqSummary.samples },
        ],
        limitations: [
          'Marker time is the trace-write time, not the interrupt entry.',
          'A maximum is an observed maximum, not a guaranteed bound.',
          ...(irqRejectedNote ? [irqRejectedNote] : []),
        ],
      },
    ))
  } else if (irqRejectedNote) {
    findings.push(finding(
      'warning',
      'Interrupt latency notes excluded',
      `${irqRejectedNote} No usable interrupt_latency samples remain. See Interrupt Latency.`,
      {
        id: 'irq_latency',
        inspect: 'Interrupt Latency',
        confidence: 'Low — no parseable interrupt_latency notes',
        limitations: [irqRejectedNote],
      },
    ))
  }

  const bounceObjs = (syncRows || []).filter(r => (r.bounceCount || 0) > 0).length
  const bounceIssues = (syncIssues || []).filter(i => {
    const kind = String(i.kind || i.type || '').toUpperCase()
    const detail = String(i.detail || '').toLowerCase()
    return kind.includes('BOUNCE') || kind.includes('MIGRATION_WHILE_HELD') || detail.includes('bounc')
  }).length
  if (bounceObjs || bounceIssues) {
    findings.push(finding(
      'warning',
      'Mutex / semaphore core-boundary bounces',
      `${bounceObjs} sync object(s) with Core bounce > 0${bounceIssues ? `; ${bounceIssues} CORE_MIGRATION_WHILE_HELD-style issue(s)` : ''}. Cross-check Core-Pair Migration Summary Bounce %.`,
      { id: 'sync_bounce' },
    ))
  } else if ((syncIssues || []).length > 0) {
    findings.push(finding(
      'warning',
      'Sync pairing issues',
      `${syncIssues.length} mutex/semaphore pairing issue(s) in scope (orphan give, unmatched take, etc.).`,
      {
        id: 'sync_issues',
        inspect: 'Mutex / Semaphore',
        confidence: 'High — unpaired STI events',
      },
    ))
  }

  appendMigrationBurstAnomaly(
    findings,
    burstRows.filter(row => !thrashNames.has(row[0])),
    { rateThreshold: MIG_BURST_RATE },
  )

  // WCET anomalies when callers pass avgNs/maxNs/runs on exec rows
  const spikeRows = []
  for (const r of execRows || []) {
    if (r.avgNs != null && r.maxNs != null && r.runs != null) {
      spikeRows.push([r.name, r.avgNs, r.maxNs, r.runs])
    }
  }
  appendWcetAnomalyFinding(findings, spikeRows, { ratioThreshold: WCET_MAX_AVG_RATIO })

  const actionable = findings.filter(f => f.severity === 'warning' || f.severity === 'error')
  if (!actionable.length && !findings.some(f => f.id === 'top_cpu')) {
    findings.push(finding(
      'info',
      'No findings under the current rules',
      'No rule produced a finding in the current scope. This is not a clean bill of health — review the tables below for detail.',
      { id: 'none' },
    ))
  }

  return enrichFindingsWithIds(findings)
}

/** @param {{severity: string, title: string, text: string}[]} findings */
export function formatAnalysisFindingsText(findings, scopeSuffix = '', {
  triageState = null,
} = {}) {
  const lines = [`Analysis Findings${scopeSuffix || ''}`.trimEnd(), '']
  lines.push(
    'Heuristic summary of load balance, WCET, blocking, thrashing, deadlines, tick health, and sync.',
    '',
  )
  if (!findings?.length) {
    lines.push('No findings under the current rules')
  } else {
    findings.forEach((f, i) => {
      const sev = String(f.severity || 'info').toUpperCase()
      const fid = String(f.id || '').trim()
      const idBit = fid ? ` id=${fid}` : ''
      lines.push(`${i + 1}. [${sev}]${idBit} ${f.title || 'Finding'}`)
      lines.push(`   ${f.text || ''}`)
      for (const ev of (f.evidence || [])) {
        if (ev && typeof ev === 'object' && ev.time != null) {
          lines.push(`   evidence: ${ev.label || 'event'} jump:${ev.time}`)
        } else if (ev) {
          lines.push(`   evidence: ${ev}`)
        }
      }
      lines.push('')
    })
  }
  if (triageState) {
    const audit = formatTriageAuditText(findings, triageState)
    if (audit) {
      lines.push('')
      lines.push(audit)
    }
  }
  return `${lines.join('\n').replace(/\n+$/, '')}\n`
}

/** @param {{severity: string, title: string, text: string}[]} findings */
export function renderWorkflowAnalysisHtml(findings, scopeSuffix = '') {
  return htmlFindingCards(findings, scopeSuffix)
}

/**
 * Build findings for a loaded trace (toolbar Analysis dialog + HTML export).
 * @param {object} trace
 * @param {number|null} lo
 * @param {number|null} hi
 * @param {object} [analysisSettings]
 */
export function collectTraceAnalysisFindings(trace, lo = null, hi = null, analysisSettings = {}) {
  if (!trace) return []

  const scale = trace.timeScale || 'ns'
  const scoped = lo != null && hi != null
  const total = scoped
    ? (hi - lo)
    : (trace.timeMax - trace.timeMin)

  const coreRows = []
  for (const core of (trace.coreNames || [])) {
    const cached = trace.coreUtilPct?.[core]
    if (!scoped && total > 0 && Number.isFinite(cached)) {
      coreRows.push({ core, pct: cached })
      continue
    }
    const segs = trace.coreSegs?.get?.(core) || []
    let active = 0
    for (const s of segs) {
      const { name } = parseTaskName(s.task)
      if (name === 'TICK' || isIdleTaskName(name)) continue
      if (scoped) {
        if (!segOverlapsRange(s, lo, hi)) continue
        active += Math.min(s.end, hi) - Math.max(s.start, lo)
      } else {
        active += s.end - s.start
      }
    }
    coreRows.push({ core, pct: total > 0 ? 100 * active / total : 0 })
  }

  const execRows = []
  const blockRows = []
  for (const [mk, segs] of (trace.segByMergeKey || [])) {
    if (!segs?.length) continue
    const raw = taskReprGet(trace, mk) || mk
    const { name } = parseTaskName(raw)
    if (isIdleTaskName(name) || name === 'TICK') continue
    const disp = taskDisplayName(raw)

    let runs = 0
    let sumNs = 0
    let maxNs = 0
    let taskTotal = 0
    for (const s of segs) {
      const d = s.end - s.start
      if (d <= 0) continue
      taskTotal += scoped ? segOverlapNs(s, lo, hi) : d
      if (scoped && !segFullyInRange(s, lo, hi)) continue
      if (segOpenAtEnd(s, trace)) continue
      runs++
      sumNs += d
      if (d > maxNs) maxNs = d
    }
    if (runs) {
      execRows.push({
        name: disp,
        runs,
        cpuPct: total > 0 ? 100 * taskTotal / total : 0,
        max: formatTime(maxNs, scale),
        avgNs: sumNs / runs,
        maxNs,
      })
    }

    if (segs.length >= 2) {
      const gaps = blockingTimeSamples(segs, lo, hi)
      if (gaps.length) {
        let maxGap = 0
        for (const gap of gaps) if (gap > maxGap) maxGap = gap
        blockRows.push({ name: disp, runs: gaps.length, max: formatTime(maxGap, scale) })
      }
    }
  }

  const syncRows = trace.hasSyncObjectInstrumentation
    ? syncObjectStatsRows(trace, lo, hi)
    : []
  const budget = Number(analysisSettings.cpuBudgetPct)
  const deadlines = analysisSettings.taskDeadlines || {}
  const hasDeadline = (Number.isFinite(budget) && budget > 0)
    || Object.keys(deadlines).length > 0

  return buildWorkflowAnalysisFindings({
    coreRows,
    execRows,
    blockRows,
    migRows: migrationRows(trace, lo, hi),
    pairRows: buildCorePairRows(trace, lo, hi),
    priorityRows: trace.hasPriorityInstrumentation
      ? priorityStatsRows(trace, lo, hi)
      : [],
    syncRows,
    // All scoped sync issues incl. trace-level ones (deadlock_risk), as desktop
    // uses trace.sync_issues filtered to scope.
    syncIssues: syncObjectIssueRows(trace, lo, hi),
    tick: tickHealthReport(trace, lo, hi),
    irqLatencyRows: interruptLatencyRows(trace, lo, hi),
    irqLatencyRejected: interruptLatencyRejectedCount(trace, lo, hi),
    deadlineViols: hasDeadline
      ? computeDeadlineViolations(trace, analysisSettings, lo, hi)
      : null,
    timeScale: scale,
  })
}
