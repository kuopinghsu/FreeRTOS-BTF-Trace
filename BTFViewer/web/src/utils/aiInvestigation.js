/**
 * Investigation plan, evidence chain, baselines, CI regression helpers.
 * Keep in sync with btf_viewer_pkg/ai_investigation.py.
 */

import { taskMergeKey } from './colors.js'
import { roundHalfEven } from './numericFormat.js'
import { formatTimeTrim } from './timeFormat.js'
import {
  INVESTIGATION_SCOPE_OPTIONS,
  buildEvidenceGraph,
  buildInvestigationCase,
  computeEvidenceCoverage,
  computeEvidenceQuality,
  enrichHypotheses,
  evidenceQualityFromScore,
  falsificationChecks,
  formatConfidenceEvolution,
  formatCoverageCountLines,
  formatExperimentVerdict,
  formatQualityFlagLines,
  historicalKnowledgeForFinding,
  mermaidLabelWithTime,
  normalizeNextSteps,
  computeNextSteps,
  supportingChecks,
  NEXT_STEP_LIMIT_MAX,
} from './aiCase.js'
import { tasksInFindingText } from './aiPlanner.js'
import {
  AI_TOOL_USAGE_CATEGORIES, recordToolUsage, seedToolUsage, summarizeToolUsage,
} from './aiToolUsage.js'

export const INVESTIGATION_PLAN_STEPS = [
  ['findings', 'Read Analysis Findings'],
  ['hypotheses', 'Rank hypotheses'],
  ['metrics', 'Query metrics / timeline'],
  ['narrow', 'Narrow cursors / zoom'],
  ['related', 'Inspect related tasks / sync'],
  ['validate', 'Validate root cause'],
  ['recommend', 'Recommend mitigation'],
]

const TOOL_STEP_MAP = {
  investigate: ['findings', 'hypotheses'],
  detect_anomalies: ['findings'],
  query_raw_metric: ['metrics'],
  search_timeline: ['metrics'],
  correlate_events: ['metrics', 'related'],
  find_critical_path: ['metrics', 'validate'],
  compare_performance: ['metrics', 'validate'],
  trigger_compare: ['metrics', 'related'],
  set_cursors: ['narrow'],
  zoom_to_range: ['narrow'],
  highlight_task: ['related'],
  open_corridor_inspector: ['related'],
  open_statistics_section: ['related'],
  add_annotation: ['validate'],
  bookmark_finding: ['validate'],
  check_budget: ['metrics', 'validate'],
  optimize: ['recommend'],
  regression_explain: ['validate', 'recommend'],
  what_if: ['recommend'],
  optimize_experiment: ['recommend'],
  analyze_traces: ['metrics', 'validate'],
  investigation_replay: ['validate'],
  generate_report: ['recommend'],
  export_report: ['recommend'],
  explain_finding: ['findings', 'hypotheses'],
  interpret_query: ['findings'],
  validate_experiment: ['validate', 'recommend'],
  manage_hypotheses: ['hypotheses', 'validate'],
  plan_investigation: ['findings', 'hypotheses'],
  suggest_scope: ['findings', 'narrow'],
  detect_contradictions: ['validate'],
  assess_evidence_sufficiency: ['validate'],
  cluster_findings: ['findings'],
  generate_fingerprint: ['findings'],
  find_similar_investigations: ['recommend'],
  regression_localize: ['metrics', 'validate'],
  build_causal_chain: ['validate'],
  generate_experiment_plan: ['recommend'],
  record_experiment_outcome: ['validate', 'recommend'],
  score_investigation: ['validate'],
  analyze_temporal_causality: ['validate'],
  build_task_dependency_graph: ['validate'],
  decompose_response_time: ['metrics', 'validate'],
  rank_root_causes: ['hypotheses', 'validate'],
  verify_claim: ['validate'],
  challenge_conclusion: ['validate'],
  investigation_memory: ['recommend'],
  cluster_incidents: ['findings'],
  close_investigation: ['validate', 'recommend'],
  analyze_distribution: ['metrics'],
  analyze_periodicity: ['metrics'],
  summarize_investigation_context: ['validate'],
}

/** Tools whose results refresh the Evidence & Validation log. Keep in sync with
 *  btf_viewer_pkg/ai_investigation.py EVIDENCE_PANEL_TOOLS. */
export const EVIDENCE_PANEL_TOOLS = [
  'investigate',
  'correlate_events',
  'find_critical_path',
  'detect_priority_inversion',
  'compare_performance',
  'search_timeline',
  'explain_finding',
  'interpret_query',
  'validate_experiment',
  'manage_hypotheses',
  'plan_investigation',
  'suggest_scope',
  'detect_contradictions',
  'assess_evidence_sufficiency',
  'cluster_findings',
  'generate_fingerprint',
  'find_similar_investigations',
  'regression_localize',
  'build_causal_chain',
  'generate_experiment_plan',
  'record_experiment_outcome',
  'score_investigation',
  'analyze_temporal_causality',
  'build_task_dependency_graph',
  'decompose_response_time',
  'rank_root_causes',
  'verify_claim',
  'challenge_conclusion',
  'investigation_memory',
  'cluster_incidents',
  'close_investigation',
  'analyze_distribution',
  'analyze_periodicity',
  'summarize_investigation_context',
]

const AGENT_TEMPLATE_IDS = new Set([
  'investigate', 'root_cause', 'verify', 'what_if', 'optimize',
  'diagnostic_report', 'auto_investigate', 'explain_finding',
])

const EVIDENCE_STAGE_TEMPLATES = new Set([
  'auto_investigate', 'investigate', 'root_cause', 'verify',
])

const FINDING_ID_RE = /^[a-z][a-z0-9_]{0,47}$/

export const DEFAULT_REGRESSION_RULES = [
  {
    id: 'migrations',
    label: 'Migrations (total)',
    metric: 'migrations',
    worse_when: 'increase_pct',
    threshold: 20.0,
  },
  {
    id: 'load_balance',
    label: 'Load Balance Score',
    metric: 'load_balance_score',
    worse_when: 'decrease_abs',
    threshold: 10.0,
  },
  {
    id: 'missed_ticks',
    label: 'Missed ticks (est.)',
    metric: 'missed_ticks',
    worse_when: 'increase_abs',
    threshold: 1.0,
  },
  {
    id: 'migrated_tasks',
    label: 'Migrated tasks',
    metric: 'migrated_tasks',
    worse_when: 'increase_pct',
    threshold: 25.0,
  },
]

export function isAgentTemplate(templateId) {
  return AGENT_TEMPLATE_IDS.has(String(templateId || '').trim())
}

/** Promote triage/scope to investigate for Start Investigation-style templates. */
export function elevateGuideStageForTemplate(stage, templateId = '') {
  let sid = String(stage || '').trim().toLowerCase()
  if (!sid || sid === 'idle' || sid === 'start') sid = 'triage'
  const tid = String(templateId || '').trim()
  if (EVIDENCE_STAGE_TEMPLATES.has(tid) && (sid === 'triage' || sid === 'scope')) {
    return 'investigate'
  }
  return sid
}

export function maxToolRoundsForTemplate(templateId = '', defaultRounds = 4) {
  return isAgentTemplate(templateId) ? 8 : Number(defaultRounds) || 4
}

export function defaultInvestigationPlan(goal = '') {
  return {
    goal: String(goal || 'Investigate the main performance problem').trim(),
    steps: INVESTIGATION_PLAN_STEPS.map(([id, label]) => ({
      id, label, status: 'pending',
    })),
  }
}

export function markPlanStepsFromTools(plan, toolNames) {
  const out = plan && typeof plan === 'object'
    ? { ...plan, steps: (plan.steps || []).map(s => ({ ...s })) }
    : defaultInvestigationPlan()
  const byId = Object.fromEntries((out.steps || []).map(s => [s.id, s]))
  for (const name of toolNames || []) {
    // The steps of a mode or a template are the tools themselves.
    for (const sid of [String(name || ''), ...(TOOL_STEP_MAP[String(name || '')] || [])]) {
      if (byId[sid]) byId[sid].status = 'done'
    }
  }
  let activated = false
  for (const step of out.steps) {
    if (step.status === 'done') continue
    if (!activated) {
      step.status = 'active'
      activated = true
    } else {
      step.status = 'pending'
    }
  }
  return out
}

/** Mark every plan step done when the final assistant answer arrives. */
export function completeInvestigationPlan(plan) {
  const out = plan && typeof plan === 'object'
    ? { ...plan, steps: (plan.steps || []).map(s => ({ ...s })) }
    : defaultInvestigationPlan()
  out.steps = (out.steps || []).map(s => ({ ...s, status: 'done' }))
  return out
}

export function slugFindingId(title, used = new Set()) {
  let base = String(title || 'finding').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '')
  if (!base) base = 'finding'
  base = base.slice(0, 40)
  if (!FINDING_ID_RE.test(base)) base = 'finding'
  let cand = base
  let n = 2
  while (used.has(cand)) {
    cand = `${base}_${n}`
    n += 1
  }
  used.add(cand)
  return cand
}

const JUMP_IN_TEXT_RE = /jump:([0-9]+(?:\.[0-9]+)?)/i

function promoteJumpTimesFromText(item) {
  const evidence = (item.evidence || [])
    .filter(e => e && typeof e === 'object')
    .map(e => ({ ...e }))
  if (evidence.some(e => e.time != null)) {
    item.evidence = evidence
    return
  }
  const blob = `${item.title || ''} ${item.text || ''}`
  const m = JUMP_IN_TEXT_RE.exec(blob)
  if (!m) {
    item.evidence = evidence
    return
  }
  const raw = Number(m[1])
  if (!Number.isFinite(raw)) {
    item.evidence = evidence
    return
  }
  const t = Number.isInteger(raw) ? Math.trunc(raw) : raw
  evidence.push({ label: 'finding text', time: t })
  item.evidence = evidence
}

export function enrichFindingsWithIds(findings) {
  const used = new Set()
  return (findings || []).map((f) => {
    const item = { ...(f || {}) }
    let fid = String(item.id || '').trim()
    if (!fid || !FINDING_ID_RE.test(fid) || used.has(fid)) {
      fid = slugFindingId(String(item.title || 'finding'), used)
    } else {
      used.add(fid)
    }
    item.id = fid
    promoteJumpTimesFromText(item)
    return item
  })
}

export function formatFindingsEvidenceChain(findings) {
  const lines = ['## Evidence', '']
  if (!findings?.length) {
    lines.push('_No findings in scope._')
    return lines.join('\n')
  }
  for (const f of findings) {
    const sev = String(f.severity || 'info').toUpperCase()
    lines.push(`- **[${sev}] ${f.title || 'Finding'}** (\`id=${f.id || ''}\`)`)
    lines.push(`  - ${f.text || ''}`)
    for (const ev of (f.evidence || [])) {
      if (ev && typeof ev === 'object') {
        const label = ev.label || ev.text || 'evidence'
        if (ev.time != null) lines.push(`  - ${label}: jump:${ev.time}`)
        else lines.push(`  - ${label}`)
      } else {
        lines.push(`  - ${ev}`)
      }
    }
  }
  return lines.join('\n')
}

export function resolveFinding(findings, findingId = '') {
  const items = enrichFindingsWithIds(findings)
  const want = String(findingId || '').trim()
  if (!want) {
    return items.find(f => f.severity === 'warning' || f.severity === 'error') || items[0] || null
  }
  const low = want.toLowerCase()
  const byId = items.find(f => String(f.id || '').toLowerCase() === low)
  if (byId) return byId
  if (/^\d+$/.test(want)) {
    const idx = Number(want) - 1
    if (idx >= 0 && idx < items.length) return items[idx]
  }
  return items.find(f => String(f.title || '').toLowerCase().includes(low)) || null
}

function firstTaskName(names) {
  const ids = names.filter(n => /\[(?:0[xX][0-9A-Fa-f]+|[0-9]+)\]$/.test(n))
  return ids.find(n => !n.toLowerCase().startsWith('core')) || ids[0] || ''
}

/** Best-effort task token from finding text (e.g. CS[28], Tmr Svc[3]).
 * Keep in sync with btf_viewer_pkg/ai_investigation._guess_task_name */
function guessTaskName(text) {
  return firstTaskName(tasksInFindingText(text))
}

/** Task token of a sentence somebody wrote: "First, pin CS[28]." names CS[28]. */
function guessTaskInProse(text) {
  return firstTaskName(String(text || '').match(/[A-Za-z_][\p{L}\p{N}_.-]*\[[^\]]+\]/gu) || [])
}

function alternativesFromHypotheses(hypotheses) {
  const alts = []
  for (let i = 0; i < (hypotheses || []).length; i += 1) {
    const h = hypotheses[i]
    if (!h || typeof h !== 'object') continue
    const hyp = String(h.hypothesis || '').trim()
    if (!hyp) continue
    alts.push({
      hypothesis: hyp,
      status: i === 0 ? 'plausible' : 'untested',
      why: String(h.why || '').trim(),
    })
  }
  return alts
}

function hypothesesForFinding(title, text) {
  const blob = `${title} ${text}`.toLowerCase()
  const hyps = []
  const add = (h, why) => hyps.push({ hypothesis: h, why })
  if (/thrash|migration|bounc/.test(blob)) {
    add('Core thrashing / lock bounce', 'High migration or bounce metrics')
    add('Missing affinity pin', 'Equal-priority fan-out across cores')
  }
  if (/block|latency|dispatch/.test(blob)) {
    add('Off-CPU blocking / mutex wait', 'Blocking gaps dominate latency')
    add('Preemption chain interference', 'Higher-priority work stretches wait')
  }
  if (/inversion|l\/m\/h|inherit/.test(blob)) {
    add('Priority inversion on shared mutex', 'L/M/H geometry in findings')
  }
  if (/wcet|cpu|execution|spike/.test(blob)) {
    add('Long execution slices / max-slice spike', 'Max vs typical execution diverge')
    add('Interrupt or critical-section stretch', 'Unexplained Max growth')
  }
  if (/load|imbalance|balance/.test(blob)) {
    add('Uneven core placement', 'Load Balance Score / σ warning')
  }
  if (/tick|missed/.test(blob)) {
    add('Tick health / tickless idle gaps', 'TICK CV or missed ticks')
  }
  if (/deadline|budget/.test(blob)) {
    add('Deadline or CPU-budget breach', 'Configured thresholds exceeded')
  }
  if (!hyps.length) {
    add('Primary finding needs metric drill-down', 'No specialised heuristic match')
  }
  return hyps
}

function suggestedToolsForFinding(title, text, depth) {
  const blob = `${title} ${text}`.toLowerCase()
  const tools = []
  const task = guessTaskName(text)
  const add = (name, arguments_, reason) => {
    tools.push({ name, arguments: arguments_, reason })
  }
  if (task) {
    if (/block|inversion|latency/.test(blob)) {
      add('query_raw_metric', { task, metric: 'blocking' }, 'Inspect off-CPU gaps')
      add('query_raw_metric', { task, metric: 'priority_inheritance' }, 'Check inherit episodes')
    }
    if (/wcet|cpu|execution|spike/.test(blob)) {
      add('query_raw_metric', { task, metric: 'execution' }, 'Inspect execution slices')
    }
    if (/migrat|thrash|bounc/.test(blob)) {
      add('query_raw_metric', { task, metric: 'migrations' }, 'Inspect migrations')
      add('open_corridor_inspector', {}, 'Open migration inspector')
    }
    add('highlight_task', { task_name_or_id: task }, 'Highlight victim task')
    add('search_timeline', { query: task, mode: 'contains' }, 'Locate task on timeline')
  } else {
    add('query_raw_metric', { task: '*', metric: 'findings' }, 'Re-read findings lines')
    add('search_timeline', { query: 'mutex', mode: 'sti' }, 'Search sync activity')
  }
  if (depth >= 2) {
    add('detect_anomalies', { limit: 8 }, 'Rank Critical/Warning anomalies')
  }
  if (task && depth >= 2) {
    add('correlate_events', { task }, 'Cross-task event correlation')
  }
  if (depth >= 3) {
    add('trigger_compare', {}, 'Compare two open tabs if available')
    add('compare_performance', {}, 'Structured A vs B performance deltas')
  }
  if (depth >= 4) {
    add('generate_report', { report_type: 'root_cause' }, 'Structured RCA report')
    add('export_report', { format: 'html' }, 'Save diagnostic report')
  }
  return tools.slice(0, Math.max(3, depth * 2))
}

/** What identifies the finding that hypotheses are about. */
function hypothesesSubject(finding) {
  return Object.fromEntries(['id', 'title', 'text'].map(k => [k, String(finding[k] || '')]))
}

/**
 * `hypotheses` of `finding` with the statuses that they have in `current`, the
 * running investigation: `{ finding, hypotheses }`. The same id with another
 * text is a finding of another range or trace.
 */
function keepHypothesisStatuses(hypotheses, finding, current) {
  const about = current?.finding
  if (!about || typeof about !== 'object') return hypotheses
  const old = hypothesesSubject(about)
  if (Object.entries(hypothesesSubject(finding)).some(([k, v]) => old[k] !== v)) return hypotheses
  const known = new Map((current.hypotheses || [])
    .filter(h => h && typeof h === 'object').map(h => [String(h.hypothesis || ''), h]))
  return hypotheses.map((h) => {
    const { status, why } = known.get(h.hypothesis) || {}
    return { ...h, ...(status && { status }), ...(why && { why }) }
  })
}

/** `current`: see keepHypothesisStatuses. */
export function buildInvestigateContext(findings, findingId = '', { depth = 2, current = null } = {}) {
  const d = Math.max(1, Math.min(5, Number(depth) || 2))
  const items = enrichFindingsWithIds(findings)
  const focus = resolveFinding(items, findingId)
  if (!focus) {
    const known = items.map(f => ({ id: f.id, severity: f.severity, title: f.title }))
    return {
      ok: false,
      message: known.length
        ? `No finding matching '${String(findingId).trim()}' (known: ${known.map(f => f.id).join(', ')})`
        : 'No Analysis Findings in scope',
      findings: known,
      focus: null,
      hypotheses: [],
      alternatives: [],
      suggested_tools: [],
      plan: defaultInvestigationPlan(),
      evidence_chain: formatFindingsEvidenceChain([]),
    }
  }
  const title = String(focus.title || '')
  const text = String(focus.text || '')
  const sev = String(focus.severity || 'info')
  const hypotheses = keepHypothesisStatuses(hypothesesForFinding(title, text), focus, current)
  const alternatives = alternativesFromHypotheses(hypotheses)
  const suggested = suggestedToolsForFinding(title, text, d)
  const related = items
    .filter(f => f.id !== focus.id)
    .slice(0, 8)
    .map(f => ({ id: f.id, severity: f.severity, title: f.title }))
  let plan = defaultInvestigationPlan(`Investigate: ${title}`)
  plan = markPlanStepsFromTools(plan, ['investigate'])
  const chain = buildRootCauseChain(focus)
  const anomalies = detectAnomalies(items, { limit: Math.max(3, d + 2) })
  const evidenceChainText = formatFindingsEvidenceChain([focus])
  const alternativesSlice = alternatives.slice(0, Math.max(1, d + 1))
  const finding = {
    id: focus.id,
    severity: sev,
    title,
    text,
    evidence: focus.evidence || [],
    task: focus.task || guessTaskName(text),
  }
  const hyps = enrichHypotheses(hypotheses.slice(0, Math.max(1, d + 1)), {
    evidence: finding.evidence,
    alternatives: alternativesSlice,
  })
  const scoreData = computeEvidenceScore(focus.evidence || [], {
    alternatives: alternativesSlice,
    evidenceChain: evidenceChainText,
  })
  // Always recompute with the finding's evidence/alternatives (desktop parity):
  // scoreData.quality is built without them and reports no direct evidence.
  const quality = computeEvidenceQuality({
    score: scoreData.score,
    breakdown: scoreData.breakdown,
    evidence: finding.evidence,
    alternatives: alternativesSlice,
    evidenceChain: evidenceChainText,
  })
  const graph = {
    finding,
    related_findings: related,
    hypotheses: hyps,
    alternatives: alternativesSlice,
    suggested_tools: suggested,
    depth: d,
    evidence_chain: evidenceChainText,
    root_cause_chain: chain,
    ranked_anomalies: (anomalies.anomalies || []).slice(0, Math.max(3, d)),
    plan,
    evidence_score: scoreData.score,
    evidence_score_breakdown: scoreData.breakdown,
    evidence_quality: quality,
    evidence_coverage: computeEvidenceCoverage({ evidence: finding.evidence }),
    evidence_graph: buildEvidenceGraph(finding, {
      evidence: finding.evidence, hypotheses: hyps, chain,
    }),
    falsification: falsificationChecks(finding),
    historical_knowledge: historicalKnowledgeForFinding(finding),
  }
  graph.investigation_case = buildInvestigationCase(graph, { scoreData })
  return {
    ok: true,
    message: `Investigation context for ${focus.id} (${hypotheses.length} hypotheses, ${suggested.length} suggested tools)`,
    ...graph,
  }
}

const CRITICAL_PATH_KIND_ORDER = {
  blocking: 0,
  sync: 1,
  priority: 2,
  execution: 3,
  migration: 4,
  search: 5,
}

/** How far `at` is from an event row; 0 inside its interval. */
function eventDistance(row, at) {
  const end = Number(row.stop ?? row.time)
  const stop = Number.isFinite(end) ? Math.max(row.time, end) : row.time
  return Math.max(row.time - at, at - stop, 0)
}

export function buildCriticalPath(events, {
  task = '', timestamp = null, limit = 20,
} = {}) {
  const lim = Math.max(1, Math.min(40, Number(limit) || 20))
  let rows = []
  for (const ev of events || []) {
    if (!ev || typeof ev !== 'object') continue
    const t = Number(ev.time)
    if (!Number.isFinite(t)) continue
    const row = {
      time: t,
      kind: String(ev.kind || 'event'),
      detail: String(ev.detail || ev.note || ''),
      task: String(ev.task || task || ''),
      core: String(ev.core || ''),
      start: ev.start,
      stop: ev.stop,
      duration: ev.duration ?? ev.gap,
    }
    if (row.stop == null && row.start != null && row.duration != null) {
      const s = Number(row.start)
      const d = Number(row.duration)
      if (Number.isFinite(s) && Number.isFinite(d)) row.stop = s + d
    }
    rows.push(row)
  }
  if (!rows.length) {
    return {
      ok: false,
      message: 'No events in scope for critical path',
      task,
      path: [],
      confidence: 'Low',
      mermaid: '',
      graph_nodes: [],
      blocking_steps: [],
      preemption_steps: [],
    }
  }
  if (timestamp != null && Number.isFinite(Number(timestamp))) {
    // Keep the nearest events; the path itself runs in time order.
    const ts = Number(timestamp)
    rows.sort((a, b) => {
      const da = eventDistance(a, ts) - eventDistance(b, ts)
      if (da !== 0) return da
      const ka = CRITICAL_PATH_KIND_ORDER[a.kind] ?? 9
      const kb = CRITICAL_PATH_KIND_ORDER[b.kind] ?? 9
      if (ka !== kb) return ka - kb
      return a.time - b.time
    })
    rows = rows.slice(0, lim)
  }
  rows.sort((a, b) => {
    if (a.time !== b.time) return a.time - b.time
    const ka = CRITICAL_PATH_KIND_ORDER[a.kind] ?? 9
    const kb = CRITICAL_PATH_KIND_ORDER[b.kind] ?? 9
    return ka - kb
  })
  rows = rows.slice(0, lim)
  const kindLabels = {
    blocking: 'Blocked / off-CPU',
    sync: 'Sync / mutex',
    priority: 'Priority inheritance',
    execution: 'On-CPU execution',
    migration: 'Core migration',
    search: 'Timeline match',
  }
  const path = rows.map((ev, i) => {
    const label = kindLabels[ev.kind] || ev.kind
    const detail = ev.detail
    let start = ev.start
    let stop = ev.stop
    const hasInterval = Number.isFinite(Number(start)) && Number.isFinite(Number(stop))
      && Number(stop) > Number(start)
    if (!hasInterval) {
      start = ev.time
      const nxt = rows[i + 1]
      stop = nxt && nxt.time > start ? nxt.time : start
    }
    return {
      step: i + 1,
      time: ev.time,
      start,
      stop,
      detail: detail ? `${label}: ${detail}` : label,
      kind: ev.kind,
      task: String(ev.task || task || ''),
      core: String(ev.core || ''),
    }
  })
  const kinds = new Set(rows.map(r => r.kind))
  let confidence = 'Low'
  if (kinds.size >= 3 && rows.length >= 4) confidence = 'High'
  else if (rows.length >= 2) confidence = 'Medium'
  // Blocking = off-CPU waits; preemption = priority boosts / migrations that
  // reshuffled who ran (best-effort from this task's own event stream).
  const blockingSteps = path.filter(p => p.kind === 'blocking')
  const preemptionSteps = path.filter(p => p.kind === 'priority' || p.kind === 'migration')
  const graphNodes = path.map(p => ({
    id: `S${p.step}`, label: p.detail, kind: p.kind, time: p.time,
  }))
  let mermaid = ''
  if (graphNodes.length >= 2) {
    const lines = ['graph LR']
    for (const node of graphNodes) {
      const safe = String(node.label).replace(/["[\]{}()]/g, "'").slice(0, 80)
      lines.push(`  ${node.id}["${safe}"]`)
    }
    for (let i = 0; i < graphNodes.length - 1; i++) {
      lines.push(`  ${graphNodes[i].id} --> ${graphNodes[i + 1].id}`)
    }
    mermaid = lines.join('\n')
  }
  return {
    ok: true,
    message: `${path.length} step critical path for ${task || 'task'}`,
    task,
    timestamp,
    path,
    confidence,
    mermaid,
    graph_nodes: graphNodes,
    blocking_steps: blockingSteps,
    preemption_steps: preemptionSteps,
  }
}

const FAILED_VERDICTS = [
  'inconclusive', 'rejected', 'refuted', 'contradicted', 'unverified',
  'fail', 'failed', 'not_verified', 'unproven',
]

function failedVerdict(verification) {
  return FAILED_VERDICTS.includes(String(verification?.verdict || '').trim().toLowerCase())
}

export function extractEvidencePanelPayload(toolName, result) {
  if (!result || typeof result !== 'object' || !result.ok) return null
  const data = result.data && typeof result.data === 'object' ? { ...result.data } : {}
  for (const key of [
    'finding', 'hypotheses', 'alternatives', 'evidence_chain',
    'events', 'path', 'checks', 'confidence', 'task', 'correlation',
    'root_cause_chain', 'historical_knowledge',
  ]) {
    if (!(key in data) && key in result) data[key] = result[key]
  }
  const name = String(toolName || '')
  const payload = {}

  if (name === 'investigate' || data.finding || data.hypotheses) {
    const finding = data.finding && typeof data.finding === 'object' ? data.finding : {}
    payload.conclusion = String(finding.title || data.conclusion || '')
    payload.subtitle = String(finding.text || '')
    const focusTask = String(finding.task || data.task || '').trim()
    const evItems = []
    for (const ev of finding.evidence || []) {
      const item = normalizeEvidenceItem(ev, { defaultTask: focusTask })
      if (item) evItems.push(item)
    }
    if (evItems.length) payload.evidence = evItems
    if (data.evidence_chain) payload.evidence_chain = String(data.evidence_chain)
    payload.alternatives = [...(data.alternatives || [])]
    payload.confidence = String(data.confidence || 'Medium')
    if (data.hypotheses?.length) {
      payload.hypotheses = [...data.hypotheses]
      if (Object.keys(finding).length) payload.hypotheses_for = hypothesesSubject(finding)
    }
    if (data.root_cause_chain?.length) payload.root_cause_chain = [...data.root_cause_chain]
    for (const extra of [
      'evidence_quality', 'evidence_coverage', 'evidence_graph',
      'falsification', 'investigation_case', 'confidence_history',
      'historical_knowledge',
    ]) {
      if (data[extra]) payload[extra] = data[extra]
    }
    if (data.explanation && !payload.subtitle) payload.subtitle = String(data.explanation)
  } else if (name === 'find_critical_path' || data.path) {
    const task = String(data.task || '')
    payload.conclusion = task ? `Critical path: ${task}` : 'Critical path'
    payload.evidence = (data.path || [])
      .filter(p => p && typeof p === 'object')
      .map(p => normalizeEvidenceItem(p, {
        defaultTask: task,
        label: String(p.detail || ''),
      }))
      .filter(Boolean)
    payload.confidence = String(data.confidence || 'Medium')
    if (data.mermaid) payload.graph_mermaid = String(data.mermaid)
  } else if (name === 'correlate_events' || data.events) {
    const task = String(data.task || '')
    payload.conclusion = task ? `Correlated events: ${task}` : 'Correlated events'
    payload.evidence = (data.events || [])
      .slice(0, 15)
      .filter(e => e && typeof e === 'object')
      .map(e => normalizeEvidenceItem(e, {
        defaultTask: task,
        label: `${e.kind}: ${e.detail}`,
      }))
      .filter(Boolean)
    payload.confidence = data.correlation != null
      ? `Correlation ${data.correlation}`
      : 'Medium'
  } else if (name === 'search_timeline' || data.times != null || result.times != null) {
    const rawTimes = data.times || result.times || []
    const times = []
    for (const t of rawTimes) {
      const n = Number(t)
      if (Number.isFinite(n)) times.push(n)
    }
    const query = String(data.query || result.query || '').trim()
    payload.conclusion = String(
      result.message
      || data.message
      || (times.length ? `${times.length} timeline hit(s)` : 'No timeline hits'),
    )
    const focusTask = String(data.task || '').trim()
    payload.evidence = times.slice(0, 20).map((t) => ({
      label: query ? `timeline: ${query}` : 'timeline hit',
      time: Number.isInteger(t) ? Math.trunc(t) : t,
      ...(focusTask ? { task: focusTask } : {}),
    }))
    payload.confidence = String(data.confidence || 'Medium')
  } else if (name === 'detect_priority_inversion' || data.inversions != null) {
    const inversions = (data.inversions || []).filter(inv => inv && typeof inv === 'object')
    const task = String(data.task || '')
    payload.conclusion = String(
      result.message
      || data.message
      || (inversions.length
        ? `${inversions.length} priority inversion(s)`
        : 'No priority inversion suspects'),
    )
    payload.evidence = inversions.slice(0, 15).map((inv) => {
      const pattern = String(inv.pattern || '').trim() || 'L/M/H inversion'
      let label = `priority: ${pattern}`
      if (inv.low) label += ` low=${inv.low}`
      if (inv.medium) label += ` med=${inv.medium}`
      if (inv.high) label += ` high=${inv.high}`
      const start = inv.time
      const stop = (start != null && inv.duration != null)
        ? Number(start) + Number(inv.duration)
        : start
      return normalizeEvidenceItem({
        label, time: start, start, stop, duration: inv.duration,
        task: inv.task || task, core: inv.core || '',
      }, { defaultTask: task })
    }).filter(Boolean)
    if (inversions.length) {
      payload.evidence_chain = `${inversions.length} priority-inversion episode(s)`
        + (task ? ` involving ${task}` : '')
    }
    payload.confidence = String(data.confidence || 'Medium')
  } else if (name === 'verify_claim' || name === 'challenge_conclusion') {
    // Structured verification is authoritative: fold the verdict into
    // payload.validation so an inconclusive / negative result cannot be
    // displayed as Confirmed regardless of prose confidence.
    let verdict = String(data.verdict || data.status || '').trim().toLowerCase()
    if (!verdict && name === 'verify_claim') {
      verdict = String(result.message || '').trim().toLowerCase() || 'inconclusive'
    }
    const checks = (data.checks || []).filter(c => c && typeof c === 'object')
    const misses = checks.filter(c => c.ok === false).map(c => String(c.detail || ''))
    // A contradiction, the last check, is what rejects a claim.
    const miss = misses.at(verdict === 'rejected' ? -1 : 0)
    const reason = String(data.reason || data.detail || data.summary || miss || '').trim()
    const claim = String(data.claim || '').trim()
    payload.conclusion = claim && verdict
      ? `${verdict[0].toUpperCase()}${verdict.slice(1)}: ${claim}`
      : String(result.message || data.message || reason || name)
    payload.confidence = String(data.confidence || 'Medium')
    if (checks.length) {
      payload.checks = checks.map(c => ({
        label: String(c.check === 'contradiction'
          ? 'agrees with findings'
          : c.label || c.check || 'check').replace(/_/g, ' '),
        status: String(c.status || (c.ok ? 'Observed' : 'Not observed')),
        detail: String(c.detail || ''),
      }))
    }
    if (verdict) {
      payload.verification = { tool: name, verdict, reason }
      payload.validation = failedVerdict(payload.verification)
        ? {
            ok: false,
            unverified: 1,
            issues: [{ kind: 'verification', detail: reason || `${name} was ${verdict}` }],
          }
        // Replaces what an earlier check of another claim said.
        : { ok: true, unverified: 0, issues: [] }
    }
  } else if (name === 'compare_performance' || data.checks) {
    // Without a regression this is the first check that passed.
    const primary = data.primary_regression
    payload.conclusion = primary?.status === 'fail'
      ? String(primary.label || 'Performance comparison')
      : 'Performance comparison'
    payload.confidence = String(data.confidence || 'Medium')
    payload.checks = [...(data.checks || [])]
  } else if (name === 'interpret_query' || data.interpreted_question) {
    payload.conclusion = String(data.interpreted_question || '')
    const scopes = (data.scope || []).map(s => String(s)).filter(Boolean)
    const mode = String(data.mode || data.kind || '')
    if (scopes.length) payload.subtitle = mode ? `${mode}: ${scopes.join(', ')}` : scopes.join(', ')
    else if (mode) payload.subtitle = mode
    payload.confidence = 'Medium'
    payload.interpreted = {
      interpreted_question: payload.conclusion,
      kind: data.kind || mode,
      mode,
      scope: scopes,
      finding_id: String(data.finding_id || ''),
      task: String(data.task || ''),
    }
  } else if (
    name === 'validate_experiment'
    || ['VALIDATED', 'PARTIALLY VALIDATED', 'DISPROVED', 'INCONCLUSIVE'].includes(data.result)
  ) {
    const resultLabel = String(data.result || 'INCONCLUSIVE')
    payload.conclusion = resultLabel
    payload.experiment = {
      result: resultLabel,
      verdict: formatExperimentVerdict(resultLabel),
      rows: [...(data.rows || [])],
    }
    payload.checks = (data.rows || [])
      .filter(row => row && typeof row === 'object')
      .map(row => ({
        label: String(row.metric || 'metric'),
        status: String(row.status || ''),
        detail: `expected ${row.expected} actual ${row.actual}`,
      }))
    payload.confidence = resultLabel === 'VALIDATED'
      ? 'High'
      : resultLabel === 'DISPROVED' ? 'Low' : 'Medium'
  } else if ([
    'plan_investigation', 'suggest_scope', 'detect_contradictions',
    'assess_evidence_sufficiency', 'cluster_findings', 'generate_fingerprint',
    'find_similar_investigations', 'regression_localize', 'build_causal_chain',
    'generate_experiment_plan', 'record_experiment_outcome', 'score_investigation',
    'analyze_temporal_causality', 'build_task_dependency_graph',
    'decompose_response_time', 'rank_root_causes',
    'investigation_memory', 'cluster_incidents',
    'close_investigation', 'analyze_distribution', 'analyze_periodicity',
    'summarize_investigation_context',
  ].includes(name) || data.steps || data.verdict || data.pattern) {
    payload.conclusion = String(result.message || data.message || name)
    payload.confidence = String(data.confidence || 'Medium')
    if (data.mermaid) payload.evidence_chain = String(data.mermaid)
  }

  const step0 = Array.isArray(data.steps) && data.steps[0] && typeof data.steps[0] === 'object'
    ? data.steps[0]
    : null
  if (step0 && ('prompt' in step0 || 'kind' in step0)) {
    payload.next_steps = normalizeNextSteps(data.steps, { limit: data.limit || 3 })
    const stop = String(data.stop_reason || '').trim()
    payload.stop_reason = stop || null
    delete payload.conclusion
  }

  if (!(
    payload.conclusion
    || payload.evidence
    || payload.evidence_chain
    || payload.alternatives?.length
    || payload.checks?.length
    || payload.next_steps != null
    || payload.stop_reason
  )) return null
  const scoreData = computeEvidenceScore(payload.evidence || [], {
    alternatives: payload.alternatives || [],
    evidenceChain: payload.evidence_chain || '',
    checks: payload.checks || [],
  })
  payload.evidence_score = scoreData.score
  payload.evidence_score_breakdown = scoreData.breakdown
  payload.evidence_score_bar = scoreData.bar
  const quality = computeEvidenceQuality({
    score: scoreData.score,
    breakdown: scoreData.breakdown,
    evidence: payload.evidence,
    alternatives: payload.alternatives,
    checks: payload.checks,
    evidenceChain: String(payload.evidence_chain || ''),
  })
  payload.evidence_quality = quality
  payload.evidence_quality_bar = quality.bar
  let finding = data.finding && typeof data.finding === 'object' ? data.finding : null
  if (!finding && payload.conclusion) {
    finding = {
      title: payload.conclusion,
      text: payload.subtitle || '',
      evidence: payload.evidence || [],
    }
  }
  // Only what ran: the tools that the result suggests are still to do.
  const ran = (data.tools_executed || []).filter(t => t !== name)
  const caseObj = buildInvestigationCase({
    finding: finding || {},
    hypotheses: payload.hypotheses || [],
    alternatives: payload.alternatives || [],
    evidence: payload.evidence || [],
    root_cause_chain: payload.root_cause_chain || [],
    plan: data.plan,
    suggested_tools: data.suggested_tools || [],
    checks: payload.checks || [],
    evidence_score: scoreData.score,
    evidence_score_breakdown: scoreData.breakdown,
    evidence_chain: payload.evidence_chain || '',
    message: payload.conclusion || '',
    tool_usage: recordToolUsage(seedToolUsage(ran), { name, result }),
  }, {
    scoreData,
    toolsRun: [...ran, name],
    conclusion: String(payload.conclusion || ''),
    confidence: String(payload.confidence || ''),
  })
  payload.investigation_case = caseObj
  payload.coverage = caseObj.evidence_coverage || caseObj.coverage
  payload.falsify = caseObj.falsification || caseObj.falsify
  payload.graph_mermaid = payload.graph_mermaid || caseObj.graph_mermaid
  payload.hypotheses_managed = caseObj.hypotheses
  if (name === 'manage_hypotheses' && payload.hypotheses?.length) {
    // Already complete; the case would rate them by this call's evidence only.
    payload.hypotheses_managed = [...payload.hypotheses]
  }
  payload.tool_reasons = caseObj.tool_reasons || []
  payload.confidence_evolution = formatConfidenceEvolution(caseObj.confidence_history)
  const hk = data.historical_knowledge || payload.historical_knowledge
  if (hk) payload.historical_knowledge = hk
  return payload
}

function evidenceItemsHaveTimes(evidence) {
  if (!Array.isArray(evidence)) return false
  return evidence.some(e => e && typeof e === 'object' && e.time != null)
}

function claimsForCoverage(payload) {
  const raw = payload?.claims
  if (Array.isArray(raw) && raw.length) {
    return raw.filter(c => c && typeof c === 'object')
  }
  const fromVal = payload?.validation?.claims
  if (Array.isArray(fromVal) && fromVal.length) {
    return fromVal.filter(c => c && typeof c === 'object')
  }
  return null
}

/** Recompute heuristic score / quality / coverage on an Evidence panel payload. */
export function refreshEvidencePanelScores(payload) {
  const out = { ...(payload || {}) }
  const scoreData = computeEvidenceScore(out.evidence || [], {
    alternatives: out.alternatives || [],
    evidenceChain: String(out.evidence_chain || ''),
    checks: out.checks || [],
  })
  out.evidence_score = scoreData.score
  out.evidence_score_breakdown = scoreData.breakdown
  out.evidence_score_bar = scoreData.bar
  const quality = computeEvidenceQuality({
    score: scoreData.score,
    breakdown: scoreData.breakdown,
    evidence: out.evidence,
    alternatives: out.alternatives,
    checks: out.checks,
    evidenceChain: String(out.evidence_chain || ''),
  })
  out.evidence_quality = quality
  out.evidence_quality_bar = quality.bar
  const coverage = computeEvidenceCoverage({
    claims: claimsForCoverage(out) || [],
    evidence: out.evidence || [],
  })
  out.coverage = coverage
  out.evidence_coverage = coverage
  if (out.investigation_case && typeof out.investigation_case === 'object') {
    out.investigation_case = {
      ...out.investigation_case,
      evidence_coverage: coverage,
      coverage,
    }
  }
  return out
}

/**
 * Carry forward timed evidence when a later tool omits it.
 * Keep in sync with btf_viewer_pkg/ai_investigation.py merge_evidence_panel_payload.
 * Also recomputes Evidence Coverage so late planner tools do not leave 0%.
 */
export function mergeEvidencePanelPayload(prev, next) {
  if (!next || typeof next !== 'object') {
    return prev && typeof prev === 'object' ? { ...prev } : next
  }
  if (!prev || typeof prev !== 'object') {
    return attachNextSteps(refreshEvidencePanelScores({ ...next }))
  }
  const out = { ...next }
  if (!evidenceItemsHaveTimes(out.evidence) && evidenceItemsHaveTimes(prev.evidence)) {
    out.evidence = [...(prev.evidence || [])]
    if (prev.trace_time_unit) out.trace_time_unit = prev.trace_time_unit
    // The verdict on this evidence stays with it.
    if (prev.verification && !out.verification) out.verification = prev.verification
  }
  if (!String(out.evidence_chain || '').trim() && String(prev.evidence_chain || '').trim()) {
    out.evidence_chain = prev.evidence_chain
  }
  if (!(out.checks && out.checks.length) && prev.checks?.length) {
    out.checks = [...prev.checks]
  }
  for (const key of [
    'alternatives', 'hypotheses', 'hypotheses_managed', 'hypotheses_for', 'root_cause_chain',
    'finding', 'subtitle', 'conclusion', 'confidence', 'coverage',
    'evidence_coverage', 'evidence_quality', 'falsification', 'investigation_case',
    'graph_mermaid', 'tool_usage', 'prose_nextsteps',
  ]) {
    // Match Python falsy lists/strings: empty [] must not wipe prior alts.
    const cur = out[key]
    const missing = cur == null
      || (Array.isArray(cur) && cur.length === 0)
      || (typeof cur === 'string' && !String(cur).trim())
    if (missing && prev[key]) out[key] = prev[key]
  }
  if ('next_steps' in next) {
    out.next_steps = next.next_steps
    if ('stop_reason' in next) out.stop_reason = next.stop_reason
  } else {
    const recomputed = computeNextSteps(out, { findings: out.analysis_findings })
    out.next_steps = recomputed.steps || []
    out.stop_reason = recomputed.stop_reason
  }
  return attachNextSteps(refreshEvidencePanelScores(out))
}

function attachNextSteps(payload) {
  if (!payload || typeof payload !== 'object') return payload
  if ('next_steps' in payload) return payload
  return refreshEvidencePanelNextSteps(payload)
}

/** Recompute next_steps after Investigation Case tools_executed updates. */
export function refreshEvidencePanelNextSteps(payload, { loadedTabCount = 1, findings = null } = {}) {
  if (!payload || typeof payload !== 'object') return payload
  const recomputed = computeNextSteps(payload, {
    loadedTabCount,
    findings: findings != null ? findings : payload.analysis_findings,
  })
  payload.next_steps = recomputed.steps || []
  payload.stop_reason = recomputed.stop_reason
  return payload
}

export function formatSnsFallbackReply(payload = null, language = 'English') {
  const data = payload && typeof payload === 'object' ? payload : {}
  const labels = evidencePanelLabels(language)
  const finding = data.finding && typeof data.finding === 'object' ? data.finding : {}
  const conclusion = String(data.conclusion || '').trim()
  const title = String(finding.title || '').trim()
  const lines = []
  if (conclusion) lines.push(localizeEvidenceToken(conclusion, labels))
  else if (title) lines.push(localizeEvidenceToken(title, labels))
  const evidence = Array.isArray(data.evidence) ? data.evidence : []
  if (conclusion.toLowerCase().startsWith('critical path') && evidence.length) {
    if (lines.length) lines.push('')
    for (const item of evidence.slice(0, 8)) {
      if (!item || typeof item !== 'object') continue
      const lab = String(item.label || '').trim()
      if (!lab) continue
      if (item.time != null) lines.push(`- ${lab} (jump:${evidenceJumpToken(item.time)})`)
      else lines.push(`- ${lab}`)
    }
  }
  const steps = Array.isArray(data.next_steps) ? data.next_steps : []
  const stepLabels = []
  for (const item of steps.slice(0, 3)) {
    if (!item || typeof item !== 'object') continue
    const lab = String(item.label || item.prompt || '').trim()
    if (lab) stepLabels.push(lab)
  }
  if (stepLabels.length) {
    if (lines.length) lines.push('')
    for (const lab of stepLabels) lines.push(`nextstep:{${lab}}`)
  }
  if (!lines.length) {
    return snsFallbackEmptyMessage(language)
  }
  return lines.join('\n')
}

function snsFallbackEmptyMessage(language = 'English') {
  const key = normalizeResponseLanguage(language)
  if (key.startsWith('Traditional Chinese') || key.includes('繁體')) {
    return '後續步驟請見「證據與驗證」。按 [Run] 繼續。'
  }
  if (key.startsWith('Simplified Chinese') || key.includes('简体')) {
    return '后续步骤请见「证据与验证」。点击 [Run] 继续。'
  }
  if (key.startsWith('Korean') || key.includes('한국')) {
    return '후속 단계는 Evidence & Validation에 있습니다. [Run]을 눌러 계속하세요.'
  }
  if (key.startsWith('Japanese') || key.includes('日本')) {
    return '次の手順は Evidence & Validation にあります。[Run] で続行してください。'
  }
  return 'Follow-ups are in Evidence & Validation. Click [Run] to continue.'
}

/** Append missing nextstep:{action} lines from host next_steps (max 3). */
export function ensureNextstepLines(text, nextSteps = null, { limit = null } = {}) {
  const src = String(text || '')
  let cap = NEXT_STEP_LIMIT_MAX
  if (limit != null) {
    const n = Number(limit)
    if (Number.isFinite(n)) cap = Math.max(0, Math.min(NEXT_STEP_LIMIT_MAX, Math.trunc(n)))
  }
  const steps = normalizeNextSteps(nextSteps, { limit: cap })
  if (!steps.length || !src.trim()) return src
  const existing = []
  for (const line of src.split(/\r?\n/)) {
    const m = NEXTSTEP_LINE_RE.exec(line)
    if (!m) continue
    const body = String(m[2] || m[3] || '').trim()
    if (body) existing.push(body)
  }
  if (existing.length >= steps.length) return src
  let taggedBlob = existing.join('\n').toLowerCase()
  const added = []
  for (const step of steps) {
    if (existing.length + added.length >= cap) break
    const prompt = String(step.prompt || '').trim()
    const label = String(step.label || '').trim()
    const reason = String(step.reason || '').trim()
    const action = prompt || reason || label
    if (!action) continue
    const low = action.toLowerCase()
    if (taggedBlob.includes(low)) continue
    if (label && taggedBlob.includes(label.toLowerCase())) continue
    const idM = /\(id=([A-Za-z][A-Za-z0-9_]{0,47})\)/.exec(prompt)
    if (idM && taggedBlob.includes(idM[1].toLowerCase())) continue
    added.push(`nextstep:{${action}}`)
    taggedBlob += `\n${low}`
  }
  if (!added.length) return src
  return `${src.replace(/\s+$/, '')}\n\n${added.join('\n')}\n`
}

function evidenceJumpToken(value) {
  const n = Number(value)
  if (!Number.isFinite(n)) return String(value ?? '')
  return Number.isInteger(n) ? String(Math.trunc(n)) : String(n)
}

const BTF_HYP_HREF_RE = /btfhyp:(?:\/\/)?([a-z_]+)\/([^?\s#]*)/i

export function btfHypHref(action, hypId = '') {
  const act = String(action || '').toLowerCase().replace(/[^a-z_]/g, '') || 'test'
  const hid = String(hypId || 'all').replace(/[^A-Za-z0-9_.-]/g, '') || 'all'
  return `btfhyp:${act}/${hid}`
}

export function parseBtfHypHref(href) {
  const m = BTF_HYP_HREF_RE.exec(String(href || ''))
  if (!m) return { action: '', hypId: '' }
  return { action: String(m[1] || '').toLowerCase(), hypId: m[2] || 'all' }
}

export function formatHypothesisActionLinks(hypId, labels = {}) {
  const hid = String(hypId || 'h1')
  const parts = [
    ['supported', 'support_action', 'Support'],
    ['rejected', 'reject_action', 'Reject'],
    ['need_evidence', 'need_evidence_action', 'Need evidence'],
    ['test', 'test_action', 'Test'],
  ].map(([action, key, fallback]) => `[${labels[key] || fallback}](${btfHypHref(action, hid)})`)
  return parts.join(' · ')
}

const BTF_SCOPE_HREF_RE = /btfscope:(?:\/\/)?([a-z_]+)\/([^?\s#]*)/i
const BTF_EXP_HREF_RE = /btfexp:(?:\/\/)?([a-z_]+)\/([^?\s#]*)/i
const BTF_NEXT_HREF_RE = /btfnext:(?:\/\/)?([a-z_]+)\/([^?\s#]*)/i
const BTF_TOOL_HREF_RE = /btftool:(?:\/\/)?([a-z_]+)\/([^?\s#]*)/i

export function btfScopeHref(action, key = '') {
  const act = String(action || '').toLowerCase().replace(/[^a-z_]/g, '') || 'run'
  const kid = String(key || 'all').replace(/[^A-Za-z0-9_. -]/g, '').trim().replace(/ /g, '_') || 'all'
  return `btfscope:${act}/${kid}`
}

export function parseBtfScopeHref(href) {
  const m = BTF_SCOPE_HREF_RE.exec(String(href || ''))
  if (!m) return { action: '', key: '' }
  return { action: String(m[1] || '').toLowerCase(), key: String(m[2] || 'all').replace(/_/g, ' ') }
}

export function formatScopeActionLinks(interpreted = null, labels = {}) {
  const data = interpreted && typeof interpreted === 'object' ? interpreted : {}
  const scopes = [...(data.scope || [])].map(s => String(s)).filter(Boolean)
  const options = [...INVESTIGATION_SCOPE_OPTIONS]
  for (const s of scopes) {
    if (!options.includes(s)) options.push(s)
  }
  const lines = []
  const question = String(data.interpreted_question || '').trim()
  if (question) lines.push(`**${labels.interpreted || 'Interpreted question'}:** ${question}`)
  lines.push('', `**${labels.scope || 'Investigation scope'}**`)
  const onLab = labels.scope_on || 'on'
  const offLab = labels.scope_off || 'off'
  for (const opt of options) {
    const active = scopes.includes(opt)
    lines.push(`- ${active ? '✓' : '○'} ${opt} [${active ? offLab : onLab}](${btfScopeHref('toggle', opt)})`)
  }
  lines.push(
    '',
    `[${labels.run_investigation || 'Run investigation'}](${btfScopeHref('run', 'all')}) `
    + `[${labels.edit_scope || 'Edit scope'}](${btfScopeHref('edit', 'all')})`,
  )
  return lines.join('\n')
}

export function btfExpHref(action, key = 'all') {
  const act = String(action || '').toLowerCase().replace(/[^a-z_]/g, '') || 'save'
  const kid = String(key || 'all').replace(/[^A-Za-z0-9_.-]/g, '') || 'all'
  return `btfexp:${act}/${kid}`
}

export function parseBtfExpHref(href) {
  const m = BTF_EXP_HREF_RE.exec(String(href || ''))
  if (!m) return { action: '', key: '' }
  return { action: String(m[1] || '').toLowerCase(), key: m[2] || 'all' }
}

export function btfNextHref(action, key = '0') {
  const act = String(action || '').toLowerCase().replace(/[^a-z_]/g, '') || 'run'
  const kid = String(key || '0').replace(/[^A-Za-z0-9_.-]/g, '') || '0'
  return `btfnext:${act}/${kid}`
}

export function parseBtfNextHref(href) {
  const m = BTF_NEXT_HREF_RE.exec(String(href || ''))
  if (!m) return { action: '', key: '' }
  return { action: String(m[1] || '').toLowerCase(), key: m[2] || '0' }
}

const NEXTSTEP_LINE_RE = /^([ \t]*)nextstep:\s*(?:\{(.*)\}|(.+?))\s*$/i
const FINDING_ID_HEADING_RE = /\(id=([A-Za-z][A-Za-z0-9_]{0,47})\)/i
/** Longer / more specific needles first. Lockstep with ai_investigation.py. */
const PROSE_STATS_SECTION_HINTS = [
  ['core-pair', 'core_pairs'],
  ['core pair', 'core_pairs'],
  ['priority inheritance', 'priority'],
  ['execution time', 'exec'],
  ['timeline anomal', 'anomalies'],
  ['tick health', 'health'],
  ['tick interval', 'health'],
  ['mutex block', 'block'],
  ['core migration', 'migrations'],
  ['dwell time', 'migrations'],
  ['load balance', 'cores'],
  ['wcet', 'exec'],
]

/** Lockstep with config.py / workflowAnalysis.js FINDING_SECTION_MAP. */
const FINDING_STATS_SECTIONS = {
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
  irq_latency: 'irq_latency',
  missed_ticks: 'health',
  sync_bounce: 'sync',
  sync_issues: 'sync',
  migration_burst_anomaly: 'migrations',
  wcet_anomaly: 'exec',
}

function findingStatsSection(fid) {
  return String(FINDING_STATS_SECTIONS[String(fid || '').trim()] || '').trim()
}

function proseStatsSection(text) {
  const blob = String(text || '').toLowerCase().replace(/[–—]/g, '-')
  for (const [needle, sid] of PROSE_STATS_SECTION_HINTS) {
    if (blob.includes(needle)) return sid
  }
  return ''
}

export function linkifyNextCheckLines(text, nextSteps = null, findings = null, proseOut = null) {
  void nextSteps
  const src = String(text || '')
  if (!src.trim()) return src
  const items = (Array.isArray(findings) ? findings : []).filter(f => f && typeof f === 'object')
  const byId = {}
  for (const f of items) {
    const fid = String(f.id || '').trim().toLowerCase()
    if (fid) byId[fid] = f
  }
  const tagged = Array.isArray(proseOut) ? proseOut : []
  const rawLines = src.split('\n')
  const lines = rawLines.map((l, idx) => (idx < rawLines.length - 1 ? l + '\n' : l))
  const out = []
  let pendingId = ''
  for (const line of lines) {
    const nl = line.endsWith('\n') ? '\n' : ''
    const raw = nl ? line.slice(0, -1) : line
    const idM = FINDING_ID_HEADING_RE.exec(raw)
    if (idM) pendingId = String(idM[1] || '').trim()
    const ns = NEXTSTEP_LINE_RE.exec(raw)
    if (ns) {
      const body = String(ns[2] != null && ns[2] !== '' ? ns[2] : (ns[3] || '')).trim()
      if (!body || body.includes('btfnext:') || body.includes('btfstats:')) {
        out.push(line)
        continue
      }
      tagged.push(body)
      const extras = [`[Run](${btfNextHref('text', String(tagged.length - 1))})`]
      let sid = findingStatsSection(pendingId)
      if (!sid && byId[String(pendingId || '').toLowerCase()]) {
        sid = findingStatsSection(String(byId[String(pendingId).toLowerCase()].id || ''))
      }
      if (!sid) sid = proseStatsSection(body)
      if (sid) extras.push(`[Open Statistics](btfstats:section/${sid})`)
      out.push(`${ns[1]}${body} ${extras.join(' ')}${nl}`)
      continue
    }
    out.push(line)
  }
  return out.join('')
}

export function btfToolHref(action, name = '') {
  const act = String(action || '').toLowerCase().replace(/[^a-z_]/g, '') || 'why'
  const kid = String(name || 'tool').replace(/[^A-Za-z0-9_.-]/g, '') || 'tool'
  return `btftool:${act}/${kid}`
}

export function parseBtfToolHref(href) {
  const m = BTF_TOOL_HREF_RE.exec(String(href || ''))
  if (!m) return { action: '', name: '' }
  return { action: String(m[1] || '').toLowerCase(), name: String(m[2] || '') }
}

/** Keep in sync with btf_viewer_pkg/ai_investigation.py EVIDENCE_PANEL_LABELS (Evidence & Validation). */
export const EVIDENCE_PANEL_LABELS = {
  English: {
    role: 'Evidence & Validation', evidence: 'Evidence', evidence_chain: 'Evidence chain',
    confidence: 'Confidence', score: 'AI Evidence Score — heuristic',
    alternatives: 'Alternative hypotheses', checklist: 'Verification checklist',
    tree: 'Investigation tree', investigation: 'Investigation', done: 'done',
    critical_path: 'Critical path', correlated_events: 'Correlated events',
    performance_comparison: 'Performance comparison', correlation: 'Correlation',
    item: 'item', check: 'check', high: 'High', medium: 'Medium', low: 'Low',
    untested: 'untested', confirmed: 'confirmed', rejected: 'rejected', plausible: 'plausible',
  },
  'Traditional Chinese (繁體中文)': {
    role: '證據與驗證', evidence: '證據', evidence_chain: '證據鏈', confidence: '置信度',
    score: 'AI 證據評分 — 啟發式', alternatives: '替代假設', checklist: '驗證清單',
    tree: '調查樹', investigation: '調查', done: '完成', critical_path: '關鍵路徑',
    correlated_events: '相關事件', performance_comparison: '性能對比', correlation: '相關性',
    item: '項目', check: '檢查', high: '高', medium: '中', low: '低',
    untested: '未驗證', confirmed: '已確認', rejected: '已排除', plausible: '可能',
  },
  'Simplified Chinese (简体中文)': {
    role: '证据与验证', evidence: '证据', evidence_chain: '证据链', confidence: '置信度',
    score: 'AI 证据评分 — 启发式', alternatives: '替代假设', checklist: '验证清单',
    tree: '调查树', investigation: '调查', done: '完成', critical_path: '关键路径',
    correlated_events: '相关事件', performance_comparison: '性能对比', correlation: '相关性',
    item: '项目', check: '检查', high: '高', medium: '中', low: '低',
    untested: '未验证', confirmed: '已确认', rejected: '已排除', plausible: '可能',
  },
  'Japanese (日本語)': {
    role: '根拠と検証', evidence: '根拠', evidence_chain: '根拠チェーン', confidence: '信頼度',
    score: 'AI 根拠スコア — ヒューリスティック', alternatives: '代替仮説', checklist: '検証チェックリスト',
    tree: '調査ツリー', investigation: '調査', done: '完了', critical_path: 'クリティカルパス',
    correlated_events: '相関イベント', performance_comparison: '性能比較', correlation: '相関',
    item: '項目', check: 'チェック', high: '高', medium: '中', low: '低',
    untested: '未検証', confirmed: '確認済み', rejected: '却下', plausible: '妥当',
  },
  'Korean (한국어)': {
    role: '증거 및 검증', evidence: '증거', evidence_chain: '증거 체인', confidence: '신뢰도',
    score: 'AI 증거 점수 — 휴리스틱', alternatives: '대안 가설', checklist: '검증 체크리스트',
    tree: '조사 트리', investigation: '조사', done: '완료', critical_path: '크리티컬 패스',
    correlated_events: '상관 이벤트', performance_comparison: '성능 비교', correlation: '상관',
    item: '항목', check: '검사', high: '높음', medium: '중간', low: '낮음',
    untested: '미검증', confirmed: '확인됨', rejected: '기각', plausible: '가능',
  },
  German: {
    role: 'Belege & Validierung', evidence: 'Belege', evidence_chain: 'Belegkette',
    confidence: 'Vertrauen', score: 'AI-Belegscore — heuristisch',
    alternatives: 'Alternative Hypothesen', checklist: 'Prüfliste', tree: 'Untersuchungsbaum',
    investigation: 'Untersuchung', done: 'fertig', critical_path: 'Kritischer Pfad',
    correlated_events: 'Korrelierte Ereignisse', performance_comparison: 'Leistungsvergleich',
    correlation: 'Korrelation', item: 'Eintrag', check: 'Prüfung', high: 'Hoch', medium: 'Mittel',
    low: 'Niedrig', untested: 'ungeprüft', confirmed: 'bestätigt', rejected: 'abgelehnt',
    plausible: 'plausibel',
  },
  French: {
    role: 'Preuves et validation', evidence: 'Preuves', evidence_chain: 'Chaîne de preuves',
    confidence: 'Confiance', score: 'Score de preuve IA — heuristique',
    alternatives: 'Hypothèses alternatives', checklist: 'Liste de vérification',
    tree: 'Arbre d\'investigation', investigation: 'Investigation', done: 'terminé',
    critical_path: 'Chemin critique', correlated_events: 'Événements corrélés',
    performance_comparison: 'Comparaison de performance', correlation: 'Corrélation',
    item: 'élément', check: 'contrôle', high: 'Élevée', medium: 'Moyenne', low: 'Faible',
    untested: 'non testé', confirmed: 'confirmé', rejected: 'rejeté', plausible: 'plausible',
  },
  Spanish: {
    role: 'Evidencia y validación', evidence: 'Evidencia', evidence_chain: 'Cadena de evidencia',
    confidence: 'Confianza', score: 'Puntuación de evidencia IA — heurística',
    alternatives: 'Hipótesis alternativas', checklist: 'Lista de verificación',
    tree: 'Árbol de investigación', investigation: 'Investigación', done: 'hecho',
    critical_path: 'Ruta crítica', correlated_events: 'Eventos correlacionados',
    performance_comparison: 'Comparación de rendimiento', correlation: 'Correlación',
    item: 'elemento', check: 'comprobación', high: 'Alta', medium: 'Media', low: 'Baja',
    untested: 'sin probar', confirmed: 'confirmado', rejected: 'rechazado', plausible: 'plausible',
  },
}

const EVIDENCE_PANEL_EXTRA = {
  English: {
    quality: 'Evidence Quality', coverage: 'Evidence Coverage',
    finding: 'Finding', direct_evidence: 'Direct evidence',
    interpretation: 'Interpretation', checks: 'Checks',
    missing_evidence: 'Missing evidence', next_action: 'Next action',
    investigation_details: 'Investigation details', status: 'Status',
    status_confirmed: 'Confirmed', status_correlated: 'Correlated',
    status_suspected: 'Suspected', status_not_observed: 'Not observed',
    status_insufficient: 'Insufficient data',
    col_time: 'Time', col_event: 'Observed event', col_task: 'Task',
    col_core: 'Core', col_duration: 'Duration', check_header: 'Check',
    observed: 'Observed', not_observed: 'Not observed',
    not_evaluated: 'Not evaluated', insufficient_evidence: 'Insufficient evidence',
    disprove: 'What would disprove this', graph: 'Evidence graph',
    supported: 'supported', possible: 'possible', needs_evidence: 'needs evidence',
    unverified: 'unverified claims', next_check: 'Recommended next check',
    supporting: 'Supporting evidence', contradicting: 'Contradicting',
    timeline_evidence: 'Timeline evidence', tools_used: 'Tools used',
    tool_usage: 'Tool Usage', calls: 'calls', uniq_tools: 'tools',
    trace_queries: 'Trace queries', raw_calls: 'Raw calls',
    cat_evidence: 'Evidence', cat_analysis: 'Analysis',
    cat_verification: 'Verification', cat_viewer: 'Viewer',
    analysis_completed: 'Analysis completed', time_used: '',
    seconds_unit: 's', failed_word: 'failed',
    rows_label: 'rows',
    cost: 'Investigation cost',
    claims: 'Claims', validation: 'Validation',
    evolution: 'Confidence evolution', privacy: 'Privacy',
    expand_all: 'Expand all', collapse_all: 'Collapse all',
  },
  'Traditional Chinese (繁體中文)': {
    quality: '證據品質', coverage: '證據覆蓋', disprove: '如何推翻此結論', graph: '證據圖',
    supported: '已支持', possible: '可能', needs_evidence: '需要證據',
    unverified: '未驗證的主張', next_check: '建議下一步',     supporting: '支持證據',
    contradicting: '矛盾證據', timeline_evidence: '時間軸證據', tools_used: '已用工具',
    tool_usage: '工具使用', calls: '次呼叫', uniq_tools: '種工具',
    trace_queries: '追蹤查詢', raw_calls: '原始呼叫',
    cat_evidence: '證據', cat_analysis: '分析',
    cat_verification: '驗證', cat_viewer: '檢視器',
    analysis_completed: '分析完成', time_used: '用時',
    seconds_unit: '秒', failed_word: '失敗',
    rows_label: '列', investigation_details: '調查詳情',
    cost: '調查成本', claims: '主張', validation: '驗證',
    evolution: '置信度演進', privacy: '隱私',
    expand_all: '全部展開', collapse_all: '全部摺疊',
  },
  'Simplified Chinese (简体中文)': {
    quality: '证据品质', coverage: '证据覆盖', disprove: '如何推翻此结论', graph: '证据图',
    supported: '已支持', possible: '可能', needs_evidence: '需要证据',
    unverified: '未验证的主张', next_check: '建议下一步',     supporting: '支持证据',
    investigation_details: '调查详情',
    cost: '调查成本', claims: '主张', validation: '验证',
    evolution: '置信度演进', privacy: '隐私',
    expand_all: '全部展开', collapse_all: '全部折叠',
  },
  'Japanese (日本語)': {
    quality: '根拠の質', coverage: '根拠カバレッジ', disprove: '反証になるもの', graph: '根拠グラフ',
    supported: '支持', possible: '可能性あり', needs_evidence: '根拠不足',
    unverified: '未検証の主張', next_check: '次の確認',     supporting: '支持する根拠',
    investigation_details: '調査詳細',
    cost: '調査コスト', claims: '主張', validation: '検証',
    evolution: '信頼度の推移', privacy: 'プライバシー',
    expand_all: 'すべて展開', collapse_all: 'すべて折りたたむ',
  },
  'Korean (한국어)': {
    quality: '증거 품질', coverage: '증거 커버리지', disprove: '이 결론을 뒤집는 증거', graph: '증거 그래프',
    supported: '지지됨', possible: '가능', needs_evidence: '증거 필요',
    unverified: '미검증 주장', next_check: '다음 확인',     supporting: '지지 증거',
    investigation_details: '조사 세부',
    cost: '조사 비용', claims: '주장', validation: '검증',
    evolution: '신뢰도 변화', privacy: '개인정보',
    expand_all: '모두 펼치기', collapse_all: '모두 접기',
  },
  German: {
    quality: 'Belegqualität', coverage: 'Belegabdeckung', disprove: 'Was würde das widerlegen',
    graph: 'Beleggraph', supported: 'gestützt', possible: 'möglich',
    needs_evidence: 'Belege nötig', unverified: 'unbestätigte Aussagen',
    next_check: 'Nächster Prüfpunkt', supporting: 'Stützende Belege',
    investigation_details: 'Untersuchungsdetails',
    cost: 'Untersuchungskosten', claims: 'Aussagen', validation: 'Validierung',
    evolution: 'Konfidenzverlauf', privacy: 'Datenschutz',
    expand_all: 'Alle aufklappen', collapse_all: 'Alle einklappen',
  },
  French: {
    quality: 'Qualité des preuves', coverage: 'Couverture des preuves',
    disprove: 'Ce qui infirmerait ceci', graph: 'Graphe de preuves',
    supported: 'étayé', possible: 'possible', needs_evidence: 'preuves nécessaires',
    unverified: 'affirmations non vérifiées', next_check: 'Prochaine vérification',
    supporting: 'Preuves à l\'appui', investigation_details: 'Détails de l\'investigation',
    cost: 'Coût d\'investigation', claims: 'Affirmations', validation: 'Validation',
    evolution: 'Évolution de la confiance', privacy: 'Confidentialité',
    expand_all: 'Tout développer', collapse_all: 'Tout réduire',
  },
  Spanish: {
    quality: 'Calidad de evidencia', coverage: 'Cobertura de evidencia',
    disprove: 'Qué refutaría esto', graph: 'Grafo de evidencia',
    supported: 'respaldado', possible: 'posible', needs_evidence: 'falta evidencia',
    unverified: 'afirmaciones no verificadas', next_check: 'Siguiente comprobación',
    supporting: 'Evidencia de apoyo', investigation_details: 'Detalles de la investigación',
    cost: 'Coste de investigación', claims: 'Afirmaciones', validation: 'Validación',
    evolution: 'Evolución de la confianza', privacy: 'Privacidad',
    expand_all: 'Expandir todo', collapse_all: 'Contraer todo',
  },
}
const EVIDENCE_PANEL_ACTIONS = {
  English: {
    historical: 'Historical knowledge', previous_issue: 'Previous issue',
    known_fix: 'Known fix', last_occurrence: 'Last occurrence',
    support_action: 'Support', reject_action: 'Reject',
    need_evidence_action: 'Need evidence', test_action: 'Test',
    compare_action: 'Compare hypotheses',
    interpreted: 'Interpreted question', scope: 'Investigation scope',
    run_investigation: 'Run investigation', edit_scope: 'Edit scope',
    experiment_result: 'Experiment result',
    hypothesis_validated: 'Hypothesis validated',
    hypothesis_disproved: 'Hypothesis disproved',
    hypothesis_partial: 'Hypothesis partially validated',
    save_knowledge: 'Save to knowledge', scope_on: 'on', scope_off: 'off',
    quality_direct: 'Direct evidence', quality_timeline: 'Timeline correlation',
    quality_metric: 'Metric correlation', quality_alternative: 'Alternative tested',
    coverage_observed: 'Directly observed', coverage_timeline: 'Timeline verified',
    coverage_metric: 'Metric verified', coverage_unverified: 'Unverified assumptions',
    why_action: 'Why?', typical_rate: 'Typical rate', current_rate: 'Current',
  },
  'Traditional Chinese (繁體中文)': {
    historical: '歷史知識', previous_issue: '先前問題', known_fix: '已知修復',
    last_occurrence: '上次出現', support_action: '支持', reject_action: '排除',
    need_evidence_action: '需要證據', test_action: '驗證', compare_action: '比較假設',
    interpreted: '解讀後的問題', scope: '調查範圍',
    run_investigation: '開始調查', edit_scope: '編輯範圍',
    experiment_result: '實驗結果',
    hypothesis_validated: '假設已成立', hypothesis_disproved: '假設已排除',
    hypothesis_partial: '假設部分成立',     save_knowledge: '存入知識庫',
    scope_on: '開', scope_off: '關',
    quality_direct: '直接證據', quality_timeline: '時間軸相關',
    quality_metric: '指標相關', quality_alternative: '已測替代假設',
    coverage_observed: '直接觀察', coverage_timeline: '時間軸已驗證',
    coverage_metric: '指標已驗證', coverage_unverified: '未驗證假設',
    why_action: '為何？', typical_rate: '典型速率', current_rate: '目前',
  },
  'Simplified Chinese (简体中文)': {
    historical: '历史知识', previous_issue: '先前问题', known_fix: '已知修复',
    last_occurrence: '上次出现', support_action: '支持', reject_action: '排除',
    need_evidence_action: '需要证据', test_action: '验证', compare_action: '比较假设',
    interpreted: '解读后的问题', scope: '调查范围',
    run_investigation: '开始调查', edit_scope: '编辑范围',
    experiment_result: '实验结果',
    hypothesis_validated: '假设已成立', hypothesis_disproved: '假设已排除',
    hypothesis_partial: '假设部分成立',     save_knowledge: '存入知识库',
    scope_on: '开', scope_off: '关',
    quality_direct: '直接证据', quality_timeline: '时间轴相关',
    quality_metric: '指标相关', quality_alternative: '已测替代假设',
    coverage_observed: '直接观察', coverage_timeline: '时间轴已验证',
    coverage_metric: '指标已验证', coverage_unverified: '未验证假设',
    why_action: '为何？', typical_rate: '典型速率', current_rate: '当前',
  },
  'Japanese (日本語)': {
    historical: '過去の知見', previous_issue: '過去の問題', known_fix: '既知の対策',
    last_occurrence: '前回の発生', support_action: '支持', reject_action: '却下',
    need_evidence_action: '根拠不足', test_action: '検証', compare_action: '仮説を比較',
    interpreted: '解釈した質問', scope: '調査範囲',
    run_investigation: '調査を実行', edit_scope: '範囲を編集',
    experiment_result: '実験結果',
    hypothesis_validated: '仮説は妥当', hypothesis_disproved: '仮説は否定',
    hypothesis_partial: '仮説は部分的に妥当',     save_knowledge: '知見に保存',
    scope_on: 'オン', scope_off: 'オフ',
    quality_direct: '直接根拠', quality_timeline: 'タイムライン相関',
    quality_metric: '指標相関', quality_alternative: '代替仮説を検証',
    coverage_observed: '直接観測', coverage_timeline: 'タイムライン検証',
    coverage_metric: '指標検証', coverage_unverified: '未検証の仮定',
    why_action: '理由', typical_rate: '典型値', current_rate: '現在',
  },
  'Korean (한국어)': {
    historical: '과거 지식', previous_issue: '이전 이슈', known_fix: '알려진 수정',
    last_occurrence: '최근 발생', support_action: '지지', reject_action: '기각',
    need_evidence_action: '증거 필요', test_action: '검증', compare_action: '가설 비교',
    interpreted: '해석된 질문', scope: '조사 범위',
    run_investigation: '조사 실행', edit_scope: '범위 편집',
    experiment_result: '실험 결과',
    hypothesis_validated: '가설 타당', hypothesis_disproved: '가설 기각',
    hypothesis_partial: '가설 부분 타당',     save_knowledge: '지식에 저장',
    scope_on: '켜짐', scope_off: '꺼짐',
    quality_direct: '직접 증거', quality_timeline: '타임라인 상관',
    quality_metric: '메트릭 상관', quality_alternative: '대안 검증',
    coverage_observed: '직접 관측', coverage_timeline: '타임라인 검증',
    coverage_metric: '메트릭 검증', coverage_unverified: '미검증 가정',
    why_action: '이유', typical_rate: '전형 비율', current_rate: '현재',
  },
  German: {
    historical: 'Historisches Wissen', previous_issue: 'Früheres Problem',
    known_fix: 'Bekannte Lösung', last_occurrence: 'Letztes Auftreten',
    support_action: 'Stützen', reject_action: 'Ablehnen',
    need_evidence_action: 'Belege nötig', test_action: 'Prüfen',
    compare_action: 'Hypothesen vergleichen',
    interpreted: 'Interpretierte Frage', scope: 'Untersuchungsbereich',
    run_investigation: 'Untersuchung starten', edit_scope: 'Bereich bearbeiten',
    experiment_result: 'Experimentergebnis',
    hypothesis_validated: 'Hypothese bestätigt',
    hypothesis_disproved: 'Hypothese widerlegt',
    hypothesis_partial: 'Hypothese teilweise bestätigt',
    save_knowledge: 'Im Wissen speichern', scope_on: 'an', scope_off: 'aus',
    quality_direct: 'Direkte Belege', quality_timeline: 'Zeitlinienkorrelation',
    quality_metric: 'Metrikkorrelation', quality_alternative: 'Alternative geprüft',
    coverage_observed: 'Direkt beobachtet', coverage_timeline: 'Zeitlinie geprüft',
    coverage_metric: 'Metrik geprüft', coverage_unverified: 'Ungeprüfte Annahmen',
    why_action: 'Warum?', typical_rate: 'Typische Rate', current_rate: 'Aktuell',
  },
  French: {
    historical: 'Connaissances historiques', previous_issue: 'Problème antérieur',
    known_fix: 'Correctif connu', last_occurrence: 'Dernière occurrence',
    support_action: 'Étayer', reject_action: 'Rejeter',
    need_evidence_action: 'Preuves nécessaires', test_action: 'Tester',
    compare_action: 'Comparer les hypothèses',
    interpreted: 'Question interprétée', scope: 'Périmètre d\'investigation',
    run_investigation: 'Lancer l\'investigation', edit_scope: 'Modifier le périmètre',
    experiment_result: 'Résultat d\'expérience',
    hypothesis_validated: 'Hypothèse validée',
    hypothesis_disproved: 'Hypothèse infirmée',
    hypothesis_partial: 'Hypothèse partiellement validée',
    save_knowledge: 'Enregistrer dans les connaissances',
    scope_on: 'oui', scope_off: 'non',
    quality_direct: 'Preuve directe', quality_timeline: 'Corrélation temporelle',
    quality_metric: 'Corrélation métrique', quality_alternative: 'Alternative testée',
    coverage_observed: 'Directement observé', coverage_timeline: 'Chronologie vérifiée',
    coverage_metric: 'Métrique vérifiée', coverage_unverified: 'Hypothèses non vérifiées',
    why_action: 'Pourquoi ?', typical_rate: 'Taux typique', current_rate: 'Actuel',
  },
  Spanish: {
    historical: 'Conocimiento histórico', previous_issue: 'Incidencia previa',
    known_fix: 'Corrección conocida', last_occurrence: 'Última aparición',
    support_action: 'Respaldar', reject_action: 'Rechazar',
    need_evidence_action: 'Falta evidencia', test_action: 'Probar',
    compare_action: 'Comparar hipótesis',
    interpreted: 'Pregunta interpretada', scope: 'Alcance de investigación',
    run_investigation: 'Ejecutar investigación', edit_scope: 'Editar alcance',
    experiment_result: 'Resultado del experimento',
    hypothesis_validated: 'Hipótesis validada',
    hypothesis_disproved: 'Hipótesis refutada',
    hypothesis_partial: 'Hipótesis parcialmente validada',
    save_knowledge: 'Guardar en conocimiento', scope_on: 'sí', scope_off: 'no',
    quality_direct: 'Evidencia directa', quality_timeline: 'Correlación temporal',
    quality_metric: 'Correlación métrica', quality_alternative: 'Alternativa comprobada',
    coverage_observed: 'Observado directamente', coverage_timeline: 'Línea de tiempo verificada',
    coverage_metric: 'Métrica verificada', coverage_unverified: 'Supuestos no verificados',
    why_action: '¿Por qué?', typical_rate: 'Tasa típica', current_rate: 'Actual',
  },
}
for (const [lang, extra] of Object.entries(EVIDENCE_PANEL_EXTRA)) {
  extra.need_evidence = extra.need_evidence || extra.needs_evidence || 'needs evidence'
  Object.assign(EVIDENCE_PANEL_LABELS[lang], extra, EVIDENCE_PANEL_ACTIONS[lang] || {})
}

const NEXT_ACTION_LABELS = {
  English: {
    run_next: 'Run',
    more_next_steps: 'More next steps…',
    investigation_complete: 'Investigation complete',
  },
  'Traditional Chinese (繁體中文)': {
    run_next: '執行',
    more_next_steps: '更多下一步…',
    investigation_complete: '調查完成',
  },
  'Simplified Chinese (简体中文)': {
    run_next: '执行',
    more_next_steps: '更多下一步…',
    investigation_complete: '调查完成',
  },
  'Japanese (日本語)': {
    run_next: '実行',
    more_next_steps: '次の手順…',
    investigation_complete: '調査完了',
  },
  'Korean (한국어)': {
    run_next: '실행',
    more_next_steps: '다음 단계 더 보기…',
    investigation_complete: '조사 완료',
  },
  German: {
    run_next: 'Ausführen',
    more_next_steps: 'Weitere nächste Schritte…',
    investigation_complete: 'Untersuchung abgeschlossen',
  },
  French: {
    run_next: 'Exécuter',
    more_next_steps: 'Autres étapes suivantes…',
    investigation_complete: 'Investigation terminée',
  },
  Spanish: {
    run_next: 'Ejecutar',
    more_next_steps: 'Más pasos siguientes…',
    investigation_complete: 'Investigación completa',
  },
}
for (const [lang, labs] of Object.entries(NEXT_ACTION_LABELS)) {
  Object.assign(EVIDENCE_PANEL_LABELS[lang], labs)
}

export function normalizeResponseLanguage(lang) {
  const want = String(lang || '').trim()
  if (want in EVIDENCE_PANEL_LABELS) return want
  const low = want.toLowerCase()
  for (const key of Object.keys(EVIDENCE_PANEL_LABELS)) {
    if (key.toLowerCase() === low || key.toLowerCase().includes(low) || low.includes(key.toLowerCase())) {
      return key
    }
  }
  if (want.includes('简体') || low.includes('simplified')) return 'Simplified Chinese (简体中文)'
  if (want.includes('繁體') || want.includes('繁体') || low.includes('traditional')) {
    return 'Traditional Chinese (繁體中文)'
  }
  if (want.includes('日本') || low.includes('japanese')) return 'Japanese (日本語)'
  if (want.includes('한국') || low.includes('korean')) return 'Korean (한국어)'
  return 'English'
}

export function evidencePanelLabels(responseLanguage = 'English') {
  const key = normalizeResponseLanguage(responseLanguage)
  return { ...EVIDENCE_PANEL_LABELS[key] }
}

const EVIDENCE_STATUS_KEYS = [
  'high', 'medium', 'low', 'untested', 'confirmed', 'rejected', 'plausible',
  'supported', 'possible', 'needs_evidence', 'need_evidence',
]
const EVIDENCE_PREFIX_KEYS = [
  'critical_path', 'correlated_events', 'performance_comparison',
]

function canonicalEvidenceStatus(text) {
  const t = String(text || '').trim()
  if (!t) return null
  const low = t.toLowerCase()
  for (const key of EVIDENCE_STATUS_KEYS) {
    if (low === key) return key
  }
  for (const langLabels of Object.values(EVIDENCE_PANEL_LABELS)) {
    for (const key of EVIDENCE_STATUS_KEYS) {
      if (t === langLabels[key]) return key
    }
  }
  return null
}

function localizeEvidenceToken(text, labels) {
  const t = String(text || '').trim()
  if (!t) return t
  const canon = canonicalEvidenceStatus(t)
  if (canon) return labels[canon]
  for (const langLabels of Object.values(EVIDENCE_PANEL_LABELS)) {
    const corr = String(langLabels.correlation || '').trim()
    if (corr && (t.startsWith(`${corr} `) || t === corr)) {
      return `${labels.correlation} ${t.slice(corr.length).trim()}`.trim()
    }
  }
  if (t.startsWith('Correlation ')) return `${labels.correlation} ${t.slice(12).trim()}`
  const englishPrefixes = {
    critical_path: ['Critical path:', 'Critical path'],
    correlated_events: ['Correlated events:', 'Correlated events'],
    performance_comparison: ['Performance comparison:', 'Performance comparison'],
  }
  for (const lk of EVIDENCE_PREFIX_KEYS) {
    const candidates = [...(englishPrefixes[lk] || [])]
    for (const langLabels of Object.values(EVIDENCE_PANEL_LABELS)) {
      const localized = String(langLabels[lk] || '').trim()
      if (localized) candidates.push(`${localized}:`, localized)
    }
    for (const prefix of candidates) {
      if (t === prefix.replace(/:$/, '')) return labels[lk]
      if (t.startsWith(prefix)) {
        const rest = t.slice(prefix.length).trim().replace(/^:\s*/, '')
        return rest ? `${labels[lk]}: ${rest}` : labels[lk]
      }
    }
  }
  return t
}


const TASK_IN_LABEL_RE = /\b([A-Za-z][A-Za-z0-9_.-]*\[\d+\])/
const CORE_IN_LABEL_RE = /\b(?:Core[_\s-]?(\d+)|C(\d+))\b/i
const DUR_IN_LABEL_RE = /\bdur(?:ation)?\s*=\s*([0-9]+(?:\.[0-9]+)?)/i

function normalizeEvidenceItem(ev, {
  defaultTask = '', defaultCore = '', label = null,
} = {}) {
  if (!ev || typeof ev !== 'object') return null
  const outLabel = String(
    label != null ? label : (ev.label || ev.text || 'evidence'),
  ).trim() || 'evidence'
  const task = String(ev.task || defaultTask || '').trim()
  const core = String(ev.core || defaultCore || '').trim()
  const time = ev.time
  let start = ev.start
  let stop = ev.stop
  const duration = ev.duration ?? ev.gap
  if (start == null && time != null) start = time
  if (stop == null && start != null && duration != null) {
    const s = Number(start)
    const d = Number(duration)
    if (Number.isFinite(s) && Number.isFinite(d)) stop = s + d
  }
  const item = { label: outLabel, time }
  if (task) item.task = task
  if (core) item.core = core
  if (start != null) item.start = start
  if (stop != null) item.stop = stop
  if (duration != null) item.duration = duration
  return item
}

export const CONCLUSION_STATUSES = [
  'confirmed', 'correlated', 'suspected', 'not_observed', 'insufficient',
]

export function conclusionStatusFromPayload(data = null) {
  const payload = data && typeof data === 'object' ? data : {}
  const quality = payload.evidence_quality && typeof payload.evidence_quality === 'object'
    ? payload.evidence_quality : {}
  const band = String(quality.band || '').trim().toLowerCase()
  const flags = quality.flags && typeof quality.flags === 'object' ? quality.flags : {}
  const evidence = (payload.evidence || []).filter(e => e && typeof e === 'object')
  const checks = (payload.checks || []).filter(c => c && typeof c === 'object')
  const validation = payload.validation && typeof payload.validation === 'object'
    ? payload.validation : {}
  const conf = String(payload.confidence || '').trim().toLowerCase()
  // The check of the final reply replaces the validation, not the verdict.
  const failed = validation.ok === false || failedVerdict(payload.verification)
  if (band === 'insufficient') return 'insufficient'
  if (!evidence.length && !String(payload.conclusion || '').trim()) return 'insufficient'
  if (!evidence.length && checks.length && checks.every((c) => {
    const s = String(c.status || '').toLowerCase()
    return ['not observed', 'not_observed', 'absent', 'none', ''].includes(s)
  })) return 'not_observed'
  if (band === 'strong' && (flags.direct_evidence || evidence.length)) {
    if (failed) return 'suspected'
    return 'confirmed'
  }
  if ((band === 'medium-high' || band === 'medium') && evidence.length) return 'correlated'
  if (conf === 'high' && evidence.length && (band === 'strong' || band === 'medium-high' || band === '')) {
    if (band === 'insufficient') return 'insufficient'
    // Structured verification is authoritative: an inconclusive / failed
    // verify_claim (validation.ok === false) can never read as Confirmed,
    // even when prose confidence says High.
    if (failed) return 'correlated'
    return band === 'strong' ? 'confirmed' : 'correlated'
  }
  if (evidence.length || String(payload.conclusion || '').trim()) return 'suspected'
  return 'insufficient'
}

/**
 * A time span in the trace's own *timeUnit*, '' when there is none. Evidence
 * saved by earlier versions does not name its unit: the bare number.
 */
export function formatEvidenceDuration(delta, timeUnit = '') {
  const d = Number(delta)
  if (!Number.isFinite(d) || !(d > 0)) return ''
  if (timeUnit) return formatTimeTrim(d, timeUnit)
  return String(d >= 1000 ? roundHalfEven(d) : Number(d.toPrecision(6)))
}

/** Duration column of an evidence row, or ''. */
export function evidenceDuration(ev, label, timeUnit = '') {
  const span = ev.start == null || ev.stop == null ? NaN : Number(ev.stop) - Number(ev.start)
  return formatEvidenceDuration(span, timeUnit)
    || formatEvidenceDuration(ev.duration ?? ev.gap, timeUnit)
    || formatEvidenceDuration(DUR_IN_LABEL_RE.exec(label)?.[1], timeUnit)
}

function evidenceRowFields(ev, timeUnit = '') {
  const label = String(ev.label || '').trim() || 'item'
  let task = String(ev.task || '').trim()
  let core = String(ev.core || '').trim()
  if (!task) {
    const m = TASK_IN_LABEL_RE.exec(label)
    if (m) task = m[1]
  }
  if (!core) {
    const m = CORE_IN_LABEL_RE.exec(label)
    if (m) core = `Core ${m[1] || m[2]}`
  }
  const slo = Number(ev.start)
  const shi = Number(ev.stop)
  let timeCell = '—'
  const dur = evidenceDuration(ev, label, timeUnit)
  if (Number.isFinite(slo) && Number.isFinite(shi) && shi > slo) {
    timeCell = `jump:${evidenceJumpToken(slo)}–jump:${evidenceJumpToken(shi)}`
  } else if (ev.time != null && Number.isFinite(Number(ev.time))) {
    timeCell = `jump:${evidenceJumpToken(ev.time)}`
  }
  return [timeCell, label, task || '—', core || '—', dur || '—']
}

/** Wrap a markdown body in a collapsible <details> block (Web + Desktop export). */
export function wrapEvidenceFold(summary, bodyLines, { open = false, nested = false } = {}) {
  const body = (Array.isArray(bodyLines) ? bodyLines : [bodyLines])
    .filter(line => line != null && String(line).length)
    .join('\n')
    .trim()
  if (!body) return []
  const title = String(summary || '').trim() || 'Details'
  const levelClass = nested ? 'ai-ev-fold-l2' : 'ai-ev-fold-l1'
  return [
    `<details class="ai-ev-fold ${levelClass}"${open ? ' open' : ''}>`,
    `<summary>${title}</summary>`,
    '',
    body,
    '',
    '</details>',
  ]
}

function nextActionMarkdownLines(data, labels) {
  let structured = normalizeNextSteps(data.next_steps)
  let stop = String(data.stop_reason || '').trim()
  if (!structured.length && data.next_steps == null) {
    const recomputed = computeNextSteps(data)
    structured = [...(recomputed.steps || [])]
    if (!stop) stop = String(recomputed.stop_reason || '').trim()
  }
  const runLab = labels.run_next || 'Run'
  const lines = []
  if (structured.length) {
    const primary = structured[0]
    lines.push(
      '',
      `**▶ ${labels.next_check || labels.next_action || 'Next check'}:** `
        + `${primary.label} [${runLab}](${btfNextHref('run', '0')})`,
    )
    const extra = structured.slice(1)
    if (extra.length) {
      const body = extra.map((step, i) => (
        `- ${step.label} [${runLab}](${btfNextHref('run', String(i + 1))})`
      ))
      lines.push(...wrapEvidenceFold(labels.more_next_steps || 'More next steps…', body))
    }
    return lines
  }
  if (stop) {
    lines.push(
      '',
      `**${labels.investigation_complete || 'Investigation complete'}** · ${stop}`,
    )
    return lines
  }
  const falsify = data.falsify && typeof data.falsify === 'object' ? data.falsify : {}
  const nxt = String(falsify.next_check || data.recommended_action || '').trim()
  if (nxt) {
    lines.push(
      '',
      `**▶ ${labels.next_check || labels.next_action || 'Next check'}:** `
        + `${nxt} [${runLab}](${btfNextHref('run', '0')})`,
    )
  }
  return lines
}

function annotateEvidenceLabel(ev, label) {
  let out = label
  const origin = String(ev.origin || ev.source || ev.result_kind || '').trim().toLowerCase()
  if (['measured', 'observed', 'direct'].includes(origin)) out = `[measured] ${out}`
  else if (['derived', 'computed'].includes(origin)) out = `[derived] ${out}`
  else if (['heuristic', 'estimate'].includes(origin)) out = `[heuristic] ${out}`
  else if (['simulated', 'simulation', 'what_if'].includes(origin)) out = `[simulated] ${out}`
  return out
}

/** Text of a trace for one Markdown table cell: a note may hold "|". */
function evidenceTableCell(text) {
  return String(text).replace(/\s*[\r\n]+\s*/g, ' ').replace(/\|/g, '\\|')
}

/**
 * Format direct evidence as a markdown table.
 * Timeline-only hits (no task/core/duration) render as a Time list.
 * Empty columns are omitted when every row lacks that field.
 * @returns {{ lines: string[], timelineOnly: boolean, count: number }}
 */
function formatDirectEvidenceTable(evidence, labels, timeUnit = '') {
  const rows = (evidence || []).filter(e => e && typeof e === 'object')
  if (!rows.length) return { lines: [], timelineOnly: false, count: 0 }
  const sliced = rows.slice(0, 20)
  const fields = sliced.map(ev => {
    const [timeCell, label, task, core, dur] = evidenceRowFields(ev, timeUnit)
    return [timeCell, annotateEvidenceLabel(ev, label), task, core, dur]
  })
  const hasTask = fields.some(r => r[2] !== '—')
  const hasCore = fields.some(r => r[3] !== '—')
  const hasDur = fields.some(r => r[4] !== '—')
  const timelineOnly = !hasTask && !hasCore && !hasDur
  if (timelineOnly) {
    const lines = [
      `| ${labels.col_time || 'Time'} |`,
      '| --- |',
    ]
    for (const [timeCell] of fields) lines.push(`| ${timeCell} |`)
    return { lines, timelineOnly: true, count: fields.length }
  }
  const headers = [labels.col_time || 'Time']
  const idxs = [0]
  headers.push(labels.col_event || 'Observed event')
  idxs.push(1)
  if (hasTask) {
    headers.push(labels.col_task || 'Task')
    idxs.push(2)
  }
  if (hasCore) {
    headers.push(labels.col_core || 'Core')
    idxs.push(3)
  }
  if (hasDur) {
    headers.push(labels.col_duration || 'Duration')
    idxs.push(4)
  }
  const sep = idxs.map((i) => (i === 4 ? '---:' : '---')).join(' | ')
  const lines = [
    `| ${headers.join(' | ')} |`,
    `| ${sep} |`,
  ]
  for (const row of fields) {
    lines.push(`| ${idxs.map(i => evidenceTableCell(row[i])).join(' | ')} |`)
  }
  return { lines, timelineOnly: false, count: fields.length }
}

function coverageCheckRows(coverage, checks, labels) {
  const out = []
  const cov = coverage && typeof coverage === 'object' ? coverage : {}
  for (const c of checks || []) {
    if (!c || typeof c !== 'object') continue
    const name = String(c.label || c.metric || labels.check || 'check')
    const status = localizeEvidenceToken(String(c.status || ''), labels)
    const detail = String(c.detail || '').trim()
    out.push([name, detail ? `${status} — ${detail}` : (status || labels.not_evaluated || 'Not evaluated')])
  }
  if (out.length) return out
  const observed = labels.observed || 'Observed'
  const notObs = labels.not_observed || 'Not observed'
  const insuff = labels.insufficient_evidence || 'Insufficient evidence'
  if (cov.directly_observed != null || cov.timeline_verified != null || cov.metric_verified != null) {
    for (const [key, title] of [
      ['directly_observed', labels.coverage_observed || 'Directly observed'],
      ['timeline_verified', labels.coverage_timeline || 'Timeline verified'],
      ['metric_verified', labels.coverage_metric || 'Metric verified'],
      ['unverified_assumptions', labels.coverage_unverified || 'Unverified assumptions'],
    ]) {
      const val = cov[key]
      if (val == null) continue
      const n = Number(val)
      if (!Number.isFinite(n)) {
        out.push([title, String(val)])
        continue
      }
      if (key === 'unverified_assumptions') out.push([title, n > 0 ? insuff : observed])
      else out.push([title, n > 0 ? observed : notObs])
    }
  }
  return out
}

/** Stable fold id for the whole Evidence & Validation log turn (Desktop btffold). */
/** Master expand/collapse for nested ai-ev-fold sections (not the panel body). */
export const EVIDENCE_SUBFOLDS_ALL = 'ev-subfolds-all'
/** @deprecated use EVIDENCE_SUBFOLDS_ALL */
export const EVIDENCE_PANEL_MESSAGE_FOLD_ID = EVIDENCE_SUBFOLDS_ALL

/** Expand or collapse every nested ai-ev-fold under an Evidence panel. */
export function syncEvidenceSubfolds(root, open) {
  root?.querySelectorAll?.('.ai-ev-panel details.ai-ev-fold').forEach((el) => {
    if (open) el.setAttribute('open', '')
    else el.removeAttribute('open')
  })
}

/** @deprecated use syncEvidenceSubfolds */
export function syncEvidencePanelFolds(root, open) {
  syncEvidenceSubfolds(root, open)
}

/** First verdict line for the collapsed Evidence & Validation header. */
export function evidencePanelSummaryLine(content) {
  for (const line of String(content || '').replace(/\r\n/g, '\n').split('\n')) {
    const s = line.trim()
    if (s) return s.replace(/\*\*/g, '')
  }
  return ''
}

export function evidencePanelToggleLabel(expanded, responseLanguage = 'English') {
  const labels = evidencePanelLabels(responseLanguage)
  return expanded
    ? (labels.collapse_all || 'Collapse all')
    : (labels.expand_all || 'Expand all')
}

const TOOL_USAGE_CAT_LABEL_KEY = {
  Evidence: 'cat_evidence', Analysis: 'cat_analysis',
  Verification: 'cat_verification', Viewer: 'cat_viewer',
}

/**
 * Compact "Tool Usage" fold for the evidence panel and the exported report.
 * Every number comes from summarizeToolUsage() so the live panel, the cost
 * line, and the export can never disagree. Returns [] when no tools ran.
 */
export function formatToolUsageFold(toolUsage, labels, { open = false, nested = false } = {}) {
  const s = summarizeToolUsage(toolUsage)
  if (!s.total) return []
  const callW = labels.calls || 'calls'
  const toolW = labels.uniq_tools || 'tools'
  let title = `${labels.tool_usage || 'Tool Usage'} · ${s.total} ${callW}`
    + ` / ${s.unique} ${toolW} · ✓ ${s.ok}`
  if (s.failed) title += ` · ✗ ${s.failed}`

  const catLabel = c => labels[TOOL_USAGE_CAT_LABEL_KEY[c]] || c
  const catParts = AI_TOOL_USAGE_CATEGORIES
    .filter(c => s.byCategory[c] > 0)
    .map(c => `${catLabel(c)} ${s.byCategory[c]}`)

  const body = []
  if (catParts.length) body.push(catParts.join(' · '))
  body.push(`${labels.trace_queries || 'Trace queries'} ${s.traceQueries}`)

  for (const cat of AI_TOOL_USAGE_CATEGORIES) {
    const rows = s.groups.filter(g => g.category === cat)
    if (!rows.length) continue
    body.push('', `**${catLabel(cat)}**`)
    for (const g of rows) {
      const times = g.count > 1 ? ` ×${g.count}` : ''
      const fail = g.failed ? ` (${g.failed} ✗)` : ''
      body.push(`- ${g.name}${times}${fail}`)
      if (g.brief) body.push(`  ${g.brief}`)
    }
  }

  if (s.total > s.unique) {
    const rawLines = (toolUsage && Array.isArray(toolUsage.calls) ? toolUsage.calls : [])
      .map(c => `- ${c.name} (${c.category})${c.ok === false ? ' — ✗' : ''}`)
    body.push(
      '',
      ...wrapEvidenceFold(
        `${labels.raw_calls || 'Raw calls'} · ${s.total}`,
        rawLines,
        { open: false, nested: true },
      ),
    )
  }

  return wrapEvidenceFold(title, body, { open, nested })
}

/** Markdown for Evidence & Validation (panel + conversation log + export). */
export function formatEvidencePanelMarkdown(data, responseLanguage = 'English') {
  if (!data || typeof data !== 'object') return ''
  const labels = evidencePanelLabels(responseLanguage)
  const lines = []

  const statusKey = conclusionStatusFromPayload(data)
  const statusLabel = {
    confirmed: labels.status_confirmed || 'Confirmed',
    correlated: labels.status_correlated || 'Correlated',
    suspected: labels.status_suspected || 'Suspected',
    not_observed: labels.status_not_observed || 'Not observed',
    insufficient: labels.status_insufficient || 'Insufficient data',
  }[statusKey] || (labels.status_suspected || 'Suspected')

  const coverage = data.coverage && typeof data.coverage === 'object' ? data.coverage : {}
  const quality = data.evidence_quality && typeof data.evidence_quality === 'object'
    ? data.evidence_quality : {}
  let confLabel = localizeEvidenceToken(String(data.confidence || '').trim(), labels)
  if (
    statusKey === 'insufficient'
    && confLabel.toLowerCase() === String(labels.high || 'High').toLowerCase()
  ) {
    confLabel = labels.low || 'Low'
  }
  let covPct
  try { covPct = Number(coverage.percent) || 0 } catch { covPct = 0 }
  const covLabel = covPct >= 80
    ? (labels.coverage_complete || 'Complete')
    : (covPct >= 40
      ? (labels.coverage_partial || 'Partial')
      : ((coverage && Object.keys(coverage).length) || Object.keys(quality).length
        ? (labels.coverage_missing || 'Missing')
        : '—'))
  const band = String(quality.band || '').trim().toLowerCase()
  const evidenceLabel = ({
    strong: labels.quality_direct || 'Direct',
    'medium-high': labels.status_correlated || 'Correlated',
    medium: labels.status_correlated || 'Correlated',
    weak: labels.quality_possible || 'Possible',
    insufficient: labels.status_insufficient || 'Insufficient',
  })[band] || ((Object.keys(quality).length)
    ? (labels.quality_possible || 'Possible')
    : '—')
  lines.push(
    `**${labels.verdict || 'Verdict'}:** ${statusLabel}`
    + ` · **${labels.coverage_short || 'Coverage'}:** ${covLabel}`
    + ` · **${labels.evidence_short || 'Evidence'}:** ${evidenceLabel}`
    + ` · **${labels.confidence || 'Confidence'}:** ${confLabel || '—'}`,
  )

  const conclusion = localizeEvidenceToken(String(data.conclusion || '').trim(), labels)
  if (conclusion) {
    let findingHdr = labels.finding || 'Finding'
    if (statusKey === 'confirmed' && String(data.confidence || '').trim().toLowerCase() === 'high') {
      findingHdr = labels.root_cause || 'Root cause'
    } else if (['confirmed', 'correlated', 'suspected'].includes(statusKey)) {
      findingHdr = labels.leading_explanation || 'Leading explanation'
    }
    lines.push('', `**${findingHdr}**`, conclusion)
  }
  const subtitle = String(data.subtitle || '').trim()
  if (subtitle && !data.evidence_chain) lines.push(subtitle.slice(0, 320))

  const interpreted = data.interpreted
  if (interpreted && typeof interpreted === 'object'
    && (interpreted.interpreted_question || interpreted.scope)) {
    lines.push('', formatScopeActionLinks(interpreted, labels))
  }
  const experiment = data.experiment
  if (experiment && typeof experiment === 'object' && experiment.result) {
    lines.push('', `**${labels.experiment_result || 'Experiment result'}:** ${experiment.result}`)
    const verdict = String(experiment.verdict || formatExperimentVerdict(experiment)).trim()
    if (verdict) lines.push(`**${verdict}**`)
    lines.push(`[${labels.save_knowledge || 'Save to knowledge'}](${btfExpHref('save', 'all')})`)
  }

  const graphSrc = String(data.graph_mermaid || '').trim()
  const tableInfo = formatDirectEvidenceTable(data.evidence || [], labels, String(data.trace_time_unit || ''))
  if (tableInfo.lines.length) {
    const title = tableInfo.timelineOnly
      ? `${labels.timeline_evidence || 'Timeline evidence'} · ${tableInfo.count}`
      : `${labels.direct_evidence || labels.evidence} · ${tableInfo.count} ${labels.rows_label || 'rows'}`
    lines.push(
      '',
      ...wrapEvidenceFold(title, tableInfo.lines, { open: false }),
    )
  }
  if (graphSrc) {
    lines.push(
      '',
      ...wrapEvidenceFold(
        labels.graph || 'Evidence graph',
        ['```mermaid', graphSrc, '```'],
        { open: false },
      ),
    )
  }
  if (data.evidence_chain) {
    lines.push(
      '',
      `**${labels.interpretation || labels.evidence_chain}**`,
      String(data.evidence_chain),
    )
  }

  const checks = (data.checks || []).filter(c => c && typeof c === 'object')
  let checkRows = coverageCheckRows(coverage, checks, labels)
  if (!checkRows.length) {
    const qflags = quality.flags && typeof quality.flags === 'object' ? quality.flags : {}
    const yes = labels.observed || 'Observed'
    const no = labels.not_observed || 'Not observed'
    for (const [fk, title] of [
      ['direct_evidence', labels.quality_direct || 'Direct evidence'],
      ['timeline_correlation', labels.quality_timeline || 'Timeline correlation'],
      ['metric_correlation', labels.quality_metric || 'Metric correlation'],
    ]) {
      const val = qflags[fk]
      if (val === true) checkRows.push([title, yes])
      else if (val === false) checkRows.push([title, no])
      else if (val != null) checkRows.push([title, localizeEvidenceToken(String(val), labels)])
    }
  }
  if (checkRows.length) {
    const checkBody = [
      `| ${labels.check_header || 'Check'} | ${labels.status || 'Status'} |`,
      '| --- | --- |',
      ...checkRows.slice(0, 12)
        .map(([name, cell]) => `| ${evidenceTableCell(name)} | ${evidenceTableCell(cell)} |`),
    ]
    lines.push(
      '',
      ...wrapEvidenceFold(
        `${labels.checks || labels.checklist || 'Checks'} · ${checkRows.length}`,
        checkBody,
        { open: false },
      ),
    )
  }

  const hypsM = (data.hypotheses_managed || []).filter(h => h && typeof h === 'object')
  const alts = (data.alternatives || []).filter(a => a && typeof a === 'object')
  const altSrc = hypsM.length ? hypsM : alts
  if (altSrc.length) {
    const altLines = []
    for (const h of altSrc.slice(0, 8)) {
      const hyp = String(h.hypothesis || '').trim()
      if (!hyp) continue
      const status = localizeEvidenceToken(String(h.status || 'needs_evidence'), labels)
      const why = String(h.why || '').trim()
      const hid = String(h.id || '')
      const actions = hid ? formatHypothesisActionLinks(hid, labels) : ''
      let bit = `- *${hyp}* (${status})`
      if (why) bit += ` — ${why}`
      if (actions) bit += ` ${actions}`
      altLines.push(bit)
    }
    if (hypsM.length) {
      altLines.push(`[${labels.compare_action || 'Compare hypotheses'}](${btfHypHref('compare', 'all')})`)
    }
    lines.push(
      '',
      ...wrapEvidenceFold(
        `${labels.alternatives} · ${altSrc.length}`,
        altLines,
        { open: false },
      ),
    )
  }

  const toolUsage = data.tool_usage
    || (data.investigation_case && data.investigation_case.tool_usage)
    || null
  const toolUsageFold = formatToolUsageFold(toolUsage, labels, { open: false })
  if (toolUsageFold.length) lines.push('', ...toolUsageFold)

  const falsify = data.falsify && typeof data.falsify === 'object' ? data.falsify : {}
  const supporting = (falsify.supporting || []).filter(Boolean)
  const disprove = (falsify.disprove || falsify.would_disprove || []).filter(Boolean)
  const contradicting = (
    falsify.contradicting || falsify.contradictions || data.contradictions || []
  ).filter(Boolean)
  if (supporting.length) {
    const supportLines = supporting.slice(0, 8).map(s => `- ${s}`)
    lines.push(
      '',
      ...wrapEvidenceFold(
        `${labels.supporting || 'Supporting'} · ${supporting.length}`,
        supportLines,
        { open: false },
      ),
    )
  }
  if (contradicting.length) {
    lines.push('', `**${labels.contradicting || 'Contradicting'}**`)
    contradicting.slice(0, 8).forEach(s => lines.push(`- ${s}`))
  }
  if (disprove.length) {
    lines.push('', `**${labels.missing_evidence || 'Missing evidence'}**`)
    disprove.forEach(s => lines.push(`- ${s}`))
  }
  const nxtLines = nextActionMarkdownLines(data, labels)
  if (nxtLines.length) lines.push(...nxtLines)

  const detailBlocks = []
  if (data.confidence) {
    const conf = String(data.confidence)
    const showConf = !(
      statusKey === 'insufficient'
      && conf.trim().toLowerCase() === String(labels.high || 'High').toLowerCase()
    )
    if (showConf) {
      detailBlocks.push(`**${labels.confidence}:** ${localizeEvidenceToken(conf, labels)}`)
    }
  }
  if (data.evidence_quality?.bar) {
    detailBlocks.push(`**${labels.quality || labels.score}:** ${data.evidence_quality.bar}`)
    detailBlocks.push(...formatQualityFlagLines(data.evidence_quality, labels))
  } else if (data.evidence_score != null) {
    detailBlocks.push(`**${labels.score}:** ${String(data.evidence_score_bar || '')}`)
  }
  if (coverage?.bar) {
    detailBlocks.push(`**${labels.coverage || 'Evidence Coverage'}:** ${coverage.bar}`)
    detailBlocks.push(...formatCoverageCountLines(coverage, labels))
  }
  const hk = data.historical_knowledge
  if (hk && typeof hk === 'object' && (hk.previous_issue || hk.message || (hk.flags || []).length)) {
    detailBlocks.push(`**${labels.historical || 'Historical knowledge'}**`)
    if (hk.previous_issue) {
      detailBlocks.push(`- ${labels.previous_issue || 'Previous issue'}: ${hk.previous_issue}`)
    }
    if (hk.known_fix) detailBlocks.push(`- ${labels.known_fix || 'Known fix'}: ${hk.known_fix}`)
    if (hk.last_occurrence) {
      detailBlocks.push(`- ${labels.last_occurrence || 'Last occurrence'}: ${hk.last_occurrence}`)
    }
    for (const flag of (hk.flags || []).slice(0, 4)) detailBlocks.push(`- ${flag}`)
    const typical = hk.typical && typeof hk.typical === 'object' ? hk.typical : {}
    const current = hk.current && typeof hk.current === 'object' ? hk.current : {}
    for (const key of ['migrations', 'migration_rate', 'blocking', 'wcet']) {
      if (key in typical || key in current) {
        if (typical[key] != null) {
          detailBlocks.push(`- ${labels.typical_rate || 'Typical rate'} (${key}): ${typical[key]}`)
        }
        if (current[key] != null) {
          detailBlocks.push(`- ${labels.current_rate || 'Current'} (${key}): ${current[key]}`)
        }
      }
    }
    const msg = String(hk.message || '').trim()
    if (msg && msg !== 'No historical match' && msg !== 'Within historical range') {
      detailBlocks.push(`- ${msg}`)
    }
  }
  const validation = data.validation
  if (validation && typeof validation === 'object' && validation.ok === false) {
    const n = Number(validation.unverified || (validation.issues || []).length)
    detailBlocks.push(`**${labels.validation || 'Validation'}:** ${n} ${labels.unverified || 'unverified claims'}`)
    for (const issue of (validation.issues || []).slice(0, 6)) {
      if (issue && typeof issue === 'object') detailBlocks.push(`- ${issue.kind}: ${issue.detail}`)
    }
    for (const flag of (validation.flags || []).slice(0, 6)) detailBlocks.push(`- ${flag}`)
  }
  const cost = String(data.cost || '').trim()
  if (cost) detailBlocks.push(`**${labels.cost || 'Investigation cost'}:** ${cost}`)
  const evo = String(data.confidence_evolution || '').trim()
  if (evo) {
    const evoLines = evo.split('\n').filter(line => line.trim()).map(line => `- ${line.trim()}`)
    detailBlocks.push(
      ...wrapEvidenceFold(labels.evolution || 'Confidence evolution', evoLines, { open: false, nested: true }),
    )
  }
  // Tool history now lives in the top-level "Tool Usage" fold (see
  // formatToolUsageFold), derived from the authoritative investigation_case
  // tool_usage record — not from data.tool_reasons.
  const chain = data.root_cause_chain || []
  const hyps = data.hypotheses || []
  if (chain.length || hyps.length) {
    const treeSrc = investigationTreeMermaid(chain, hyps)
    if (treeSrc) {
      detailBlocks.push(
        ...wrapEvidenceFold(
          labels.tree || 'Investigation tree',
          ['```mermaid', treeSrc.trim(), '```'],
          { open: false, nested: true },
        ),
      )
    }
  }

  if (detailBlocks.length) {
    lines.push(
      '',
      ...wrapEvidenceFold(
        labels.investigation_details || 'Investigation details',
        detailBlocks,
        { open: true },
      ),
    )
  }
  return lines.join('\n').trim()
}

export function formatInvestigationPlanStatus(plan, responseLanguage = 'English') {
  if (!plan || typeof plan !== 'object') return ''
  const labels = evidencePanelLabels(responseLanguage)
  const steps = (plan.steps || []).filter(s => s && typeof s === 'object')
  const total = steps.length
  const done = steps.filter(s => String(s.status || '') === 'done').length
  let active = steps.find(s => String(s.status || '') === 'active')
  if (!active) active = steps.find(s => String(s.status || '') !== 'done')
  const stepLabel = String(active?.label || active?.id || '').trim()
  const inv = labels.investigation
  if (!total) return inv
  if (done >= total) return `${inv}  ${done}/${total}  ${labels.done}`
  if (stepLabel) return `${inv}  ${done}/${total}  ${stepLabel}`
  return `${inv}  ${done}/${total}`
}

export function evaluateRegression(candidate, baseline, { rules = DEFAULT_REGRESSION_RULES } = {}) {
  const cand = candidate?.metrics ? candidate.metrics : (candidate || {})
  const base = baseline?.metrics ? baseline.metrics : (baseline || {})
  const checks = []
  let failed = false
  for (const rule of rules) {
    const mid = String(rule.metric || '')
    const a = cand[mid]
    const b = base[mid]
    let status
    let detail = 'missing metric'
    let delta = null
    if (a == null || b == null) {
      status = 'skip'
    } else {
      const av = Number(a)
      const bv = Number(b)
      if (!Number.isFinite(av) || !Number.isFinite(bv)) {
        status = 'skip'
        detail = 'non-numeric'
      } else {
        const thr = Number(rule.threshold) || 0
        const mode = String(rule.worse_when || '')
        if (mode === 'increase_pct') {
          delta = bv === 0 ? (av > 0 ? 100 : 0) : 100 * (av - bv) / Math.abs(bv)
          if (delta >= thr) {
            status = 'fail'
            failed = true
            detail = `+${delta.toFixed(1)}% (threshold ${thr}%)`
          } else {
            status = 'pass'
            detail = `${delta >= 0 ? '+' : ''}${delta.toFixed(1)}% (threshold ${thr}%)`
          }
        } else if (mode === 'decrease_abs') {
          delta = bv - av
          if (delta >= thr) {
            status = 'fail'
            failed = true
            detail = `dropped ${delta.toFixed(1)} (threshold ${thr})`
          } else {
            status = 'pass'
            detail = `Δ score ${(av - bv) >= 0 ? '+' : ''}${(av - bv).toFixed(1)} (threshold −${thr})`
          }
        } else if (mode === 'increase_abs') {
          delta = av - bv
          if (delta >= thr) {
            status = 'fail'
            failed = true
            detail = `+${delta.toFixed(1)} (threshold ${thr})`
          } else {
            status = 'pass'
            detail = `${delta >= 0 ? '+' : ''}${delta.toFixed(1)} (threshold ${thr})`
          }
        } else {
          status = 'skip'
          detail = `unknown rule ${mode}`
        }
      }
    }
    checks.push({
      id: rule.id,
      label: rule.label || mid,
      status,
      detail,
      candidate: a,
      baseline: b,
      delta,
    })
  }
  return {
    ok: !failed,
    failed,
    checks,
    summary: failed ? 'REGRESSION DETECTED' : 'No regression vs baseline',
  }
}

export function formatRegressionReport(result, { title = '', aRole = 'candidate' } = {}) {
  // aRole names which side the A= / B= columns describe: 'candidate' (default,
  // CLI low-level gate) or 'baseline' (Trace Compare contract: A is Baseline A,
  // B is Candidate B), matching compare_performance payloads.
  const aFirstIsBaseline = String(aRole || 'candidate').toLowerCase() === 'baseline'
  const lines = [
    `BTF AI / CI Analysis${title ? ` — ${title}` : ''}`,
    '',
    `${result.failed ? '❌' : '✅'} ${result.summary || ''}`,
    '',
  ]
  for (const c of result.checks || []) {
    const mark = { pass: '✓', fail: '✗', skip: '·' }[c.status] || '?'
    const aVal = aFirstIsBaseline ? c.baseline : c.candidate
    const bVal = aFirstIsBaseline ? c.candidate : c.baseline
    lines.push(`${mark} ${c.label}: ${c.detail} (A=${aVal}, B=${bVal})`)
  }
  lines.push('')
  lines.push(`CI status: ${result.failed ? 'FAILED' : 'PASSED'}`)
  return `${lines.join('\n')}\n`
}

export function appendWcetAnomalyFinding(findings, spikeRows, { ratioThreshold = 5.0 } = {}) {
  const spikes = []
  for (const [name, avgNs, maxNs, runs] of spikeRows || []) {
    if (runs < 5 || !(avgNs > 0)) continue
    const ratio = maxNs / avgNs
    if (ratio >= ratioThreshold) {
      spikes.push(`${name} (Max/Avg=${ratio.toFixed(1)}×, n=${runs})`)
    }
  }
  if (spikes.length) {
    findings.push({
      id: 'wcet_anomaly',
      severity: 'warning',
      title: 'Anomaly: max observed slice far above typical execution',
      text: `Execution Max is much larger than Avg — multimodal or bursty slices: ${spikes.slice(0, 5).join('; ')}. Open Execution Time and jump to Max.`,
      evidence: [],
    })
  }
  return findings
}

export function appendMigrationBurstAnomaly(findings, burstRows, { rateThreshold = 10.0 } = {}) {
  const bursts = []
  for (const [name, rate, nMig] of burstRows || []) {
    if (rate >= rateThreshold && nMig >= 10) {
      bursts.push(`${name} (${rate.toFixed(1)}/s, Migr=${nMig})`)
    }
  }
  if (bursts.length) {
    findings.push({
      id: 'migration_burst_anomaly',
      severity: 'warning',
      title: 'Anomaly: migration burst',
      text: `Migration rate far above thrash heuristic: ${bursts.slice(0, 5).join('; ')}. Check the Migration & Corridor Inspector for a short thrash window.`,
      evidence: [],
    })
  }
  return findings
}

/** Baseline JSON payload from a trace summary snapshot (snake or camel keys). */
export function snapshotFromSummary(summary, { name = '' } = {}) {
  const s = summary || {}
  return {
    version: 1,
    name: name || '',
    metrics: {
      span_ns: s.span_ns ?? s.spanNs,
      tasks: s.tasks,
      segments: s.segments,
      migrations: s.migrations,
      migrated_tasks: s.migrated_tasks ?? s.migratedTasks,
      load_balance_score: s.load_balance_score ?? s.loadBalanceScore,
      load_balance_sigma: s.load_balance_sigma ?? s.loadBalanceSigma,
      missed_ticks: s.missed_ticks ?? s.missedTicks,
      tick_health: s.tick_health ?? s.tickHealth,
      context_switches: s.context_switches ?? s.contextSwitches,
    },
  }
}

const ANOMALY_ID_BOOST = new Set([
  'wcet_anomaly', 'migration_burst_anomaly', 'thrashing', 'blocking',
  'priority_inversion', 'deadlines', 'missed_ticks', 'tick_health',
  'irq_latency',
  'sync_bounce', 'hot_pairs',
])
const SEV_RANK = { error: 0, warning: 1, info: 2 }

export function detectAnomalies(findings, { limit = 10 } = {}) {
  const lim = Math.max(1, Math.min(40, Number(limit) || 10))
  const items = enrichFindingsWithIds(findings)
  const ranked = items.map((f, i) => {
    const sev = String(f.severity || 'info').toLowerCase()
    const fid = String(f.id || '')
    const boost = ANOMALY_ID_BOOST.has(fid) ? 0 : 1
    return [SEV_RANK[sev] ?? 3, boost, i, f]
  })
  ranked.sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2])
  const anomalies = []
  const counts = { critical: 0, warning: 0, info: 0 }
  ranked.slice(0, lim).forEach((row, idx) => {
    const f = row[3]
    const sev = String(f.severity || 'info').toLowerCase()
    const band = sev === 'error' ? 'critical' : (sev === 'warning' ? 'warning' : 'info')
    counts[band] = (counts[band] || 0) + 1
    anomalies.push({
      rank: idx + 1,
      band,
      severity: sev,
      id: f.id,
      title: f.title,
      text: f.text,
      task: f.task || guessTaskName(String(f.text || '')),
      evidence: [...(f.evidence || [])],
    })
  })
  return {
    ok: true,
    message: (
      `${anomalies.length} ranked anomal${anomalies.length === 1 ? 'y' : 'ies'} `
      + `(critical=${counts.critical}, warning=${counts.warning}, info=${counts.info})`
    ),
    anomalies,
    counts,
    total_findings: items.length,
  }
}

const MUTEX_ADDR_RE = /mutex\D{0,12}(0x[0-9a-fA-F]+)/i

function piContextFromFindings(findings, low, mediums) {
  const exclude = new Set([String(low || '').toLowerCase(), ...(mediums || []).map(m => String(m || '').toLowerCase())])
  for (const f of findings || []) {
    const blob = `${f.title || ''} ${f.text || ''}`
    if (!blob.toLowerCase().includes(String(low || '').toLowerCase())) continue
    let mutex = ''
    const m = MUTEX_ADDR_RE.exec(blob)
    if (m) mutex = m[1]
    let high = ''
    for (const tok of blob.match(/\b[A-Za-z_]\w*\[[0-9]+\]/g) || []) {
      if (!exclude.has(tok.toLowerCase())) { high = tok; break }
    }
    if (mutex || high) return [mutex, high]
  }
  return ['', '']
}

export function detectPriorityInversion(episodes, findings = null, {
  task = '', window = null,
} = {}) {
  const taskS = String(task || '').trim()
  let rows = (episodes || []).filter(e => e && typeof e === 'object')

  const rowMatchesTask = (e) => {
    if (String(e.task || '').trim().toLowerCase() === taskS.toLowerCase()) return true
    for (const m of e.medium_tasks || []) {
      const label = (m && typeof m === 'object') ? m.label : m
      if (String(label || '').trim().toLowerCase() === taskS.toLowerCase()) return true
    }
    return false
  }
  if (taskS) rows = rows.filter(rowMatchesTask)

  let win = null
  if (window != null) {
    const w = Number(window)
    if (Number.isFinite(w)) win = w
  }
  const duration = (e) => {
    if (e.duration != null) {
      const d = Number(e.duration)
      return Number.isFinite(d) ? d : null
    }
    if (e.start == null || e.stop == null) return null
    const d = Number(e.stop) - Number(e.start)
    return Number.isFinite(d) ? d : null
  }
  if (win && win > 0) {
    rows = rows.filter(e => { const d = duration(e); return d == null || d >= win })
  }

  const suspects = rows.filter(e => e.inversion_suspect)
  const items = findings ? enrichFindingsWithIds(findings) : []
  const inversions = []
  for (const e of suspects) {
    const lowLabel = String(e.task || taskS || '').trim() || '?'
    const mediums = (e.medium_tasks || [])
      .map(m => String((m && typeof m === 'object') ? m.label : m).trim())
      .filter(Boolean)
    const [mutex, high] = piContextFromFindings(items, lowLabel, mediums)
    const start = e.start
    const stop = e.stop
    let dur = e.duration
    if (dur == null && start != null && stop != null) {
      const d = Number(stop) - Number(start)
      dur = Number.isFinite(d) ? d : null
    }
    inversions.push({
      high,
      medium: mediums[0] || '',
      medium_tasks: mediums,
      low: lowLabel,
      mutex,
      time: start,
      duration: dur,
      base_pri: e.base_pri,
      peak_pri: e.peak_pri,
      pattern: e.pattern || '',
    })
  }
  inversions.sort((a, b) => {
    const at = a.time == null, bt = b.time == null
    if (at !== bt) return at ? 1 : -1
    return (a.time ?? 0) - (b.time ?? 0)
  })
  let confidence
  if (!rows.length) confidence = 'Low'
  else if (inversions.some(inv => inv.high && inv.mutex)) confidence = 'High'
  else if (inversions.length) confidence = 'Medium'
  else confidence = 'Low'
  const focusTask = taskS || (inversions.length ? inversions[0].low : '')
  return {
    ok: true,
    message: inversions.length
      ? `${inversions.length} priority inversion(s) detected`
      : 'No priority inversion suspects in scope',
    task: taskS,
    inversions,
    count: inversions.length,
    confidence,
    suggested_tools: focusTask ? [
      {
        name: 'query_raw_metric',
        arguments: { task: focusTask, metric: 'priority_inheritance' },
        reason: 'Inspect raw PI boost episodes',
      },
      {
        name: 'correlate_events',
        arguments: { task: focusTask },
        reason: 'Cross-task timeline around the inversion',
      },
    ] : [],
  }
}

const STOPWORDS = new Set([
  'the', 'a', 'an', 'and', 'or', 'of', 'to', 'in', 'on', 'for', 'with',
  'is', 'are', 'this', 'that', 'at', 'by', 'from', 'into', 'than', 'was',
  'were', 'has', 'have', 'had', 'its', "it's", 'task', 'tasks',
])

const RELATED_METRIC_KEYWORDS = {
  priority_inheritance: ['inversion', 'inherit', 'priority', 'l/m/h', 'mutex', 'boost'],
  execution: ['wcet', 'cpu', 'execution', 'spike', 'slice'],
  migrations: ['migrat', 'thrash', 'bounc', 'core'],
  blocking: ['block', 'latency', 'wait', 'dispatch'],
  sync: ['mutex', 'semaphore', 'lock', 'sync'],
  findings: [],
}

function findingKeywords(f) {
  const blob = `${f.title || ''} ${f.text || ''}`.toLowerCase()
  const tokens = blob.match(/[a-z][a-z0-9_]{3,}/g) || []
  return new Set(tokens.filter(t => !STOPWORDS.has(t)))
}

function findingEvidenceTimes(f) {
  const times = []
  for (const ev of f.evidence || []) {
    if (ev && typeof ev === 'object' && ev.time != null) {
      const t = Number(ev.time)
      if (Number.isFinite(t)) times.push(t)
    }
  }
  return times
}

export function findRelatedFindings(findings, {
  findingId = '', task = '', metric = '', window = null, limit = 10,
} = {}) {
  const lim = Math.max(1, Math.min(40, Number(limit) || 10))
  const items = enrichFindingsWithIds(findings)
  if (!items.length) {
    return {
      ok: false, message: 'No Analysis Findings in scope', focus: null, related: [], count: 0,
    }
  }
  const focus = findingId ? resolveFinding(items, findingId) : null
  const taskS = String(task || '').trim()
  const metricKey = String(metric || '').trim().toLowerCase()
  const keywords = new Set(RELATED_METRIC_KEYWORDS[metricKey] || [])
  let focusTask = ''
  let focusKeywords = new Set()
  let focusTimes = []
  if (focus) {
    focusTask = String(focus.task || guessTaskName(String(focus.text || ''))).trim()
    focusKeywords = findingKeywords(focus)
    focusTimes = findingEvidenceTimes(focus)
  }
  let win = null
  if (window != null) {
    const w = Number(window)
    if (Number.isFinite(w)) win = w
  }
  const scored = []
  for (const f of items) {
    if (focus && f.id === focus.id) continue
    const reasons = []
    let score = 0
    const fTask = String(f.task || guessTaskName(String(f.text || ''))).trim()
    if (taskS && fTask && fTask.toLowerCase() === taskS.toLowerCase()) {
      score += 2.0
      reasons.push(`shares task ${fTask}`)
    }
    if (focusTask && fTask && fTask.toLowerCase() === focusTask.toLowerCase()
      && !(taskS && fTask.toLowerCase() === taskS.toLowerCase())) {
      score += 2.0
      reasons.push(`shares task ${fTask}`)
    }
    if (keywords.size) {
      const blob = `${f.title} ${f.text}`.toLowerCase()
      const hits = [...keywords].filter(k => blob.includes(k)).sort()
      if (hits.length) {
        score += 1.0 * hits.length
        reasons.push(`mentions ${hits.join(', ')}`)
      }
    }
    if (focusKeywords.size) {
      const shared = [...focusKeywords].filter(k => findingKeywords(f).has(k)).sort()
      if (shared.length) {
        score += 0.5 * shared.length
        reasons.push(`shared keyword(s): ${shared.join(', ')}`)
      }
    }
    if (win && win > 0 && focusTimes.length) {
      const fTimes = findingEvidenceTimes(f)
      if (focusTimes.some(t => fTimes.some(ft => Math.abs(t - ft) <= win))) {
        score += 1.0
        reasons.push('within time window')
      }
    }
    if (focus && !reasons.length) {
      const fRank = SEV_RANK[String(f.severity || 'info').toLowerCase()] ?? 3
      const focusRank = SEV_RANK[String(focus.severity || 'info').toLowerCase()] ?? 3
      if (Math.abs(fRank - focusRank) <= 1) {
        score += 0.25
        reasons.push('adjacent severity')
      }
    }
    if (score > 0) scored.push([score, f, reasons])
  }
  scored.sort((a, b) => b[0] - a[0])
  const related = scored.slice(0, lim).map(([score, f, reasons]) => ({
    id: f.id,
    title: f.title,
    severity: f.severity,
    task: f.task || guessTaskName(String(f.text || '')),
    score: Math.round(score * 100) / 100,
    reasons,
  }))
  return {
    ok: true,
    message: `${related.length} related finding(s)`
      + (focus ? ` for ${focus.id}` : ''),
    focus: focus ? { id: focus.id, title: focus.title } : null,
    related,
    count: related.length,
  }
}

const COMPARE_TASK_METRIC_FIELDS = {
  execution: ['count', 'total', 'max', 'mean'],
  blocking: ['count', 'total', 'max'],
  migrations: ['count'],
  priority_inheritance: ['count'],
}

export function compareTasksMetrics(taskA, taskB, dataA, dataB, { metrics = null } = {}) {
  let wanted = (metrics || Object.keys(COMPARE_TASK_METRIC_FIELDS))
    .filter(m => COMPARE_TASK_METRIC_FIELDS[m])
  if (!wanted.length) wanted = Object.keys(COMPARE_TASK_METRIC_FIELDS)
  const da = dataA || {}
  const db = dataB || {}
  const rows = []
  for (const metric of wanted) {
    const ma = (da[metric] && typeof da[metric] === 'object') ? da[metric] : {}
    const mb = (db[metric] && typeof db[metric] === 'object') ? db[metric] : {}
    if (!Object.keys(ma).length && !Object.keys(mb).length) continue
    for (const field of COMPARE_TASK_METRIC_FIELDS[metric]) {
      const va = ma[field]
      const vb = mb[field]
      let delta = null
      let pct = null
      if (typeof va === 'number' && typeof vb === 'number') {
        delta = va - vb
        pct = vb ? (100.0 * delta / vb) : (va ? 100.0 : 0.0)
      }
      rows.push({
        metric,
        field,
        a: va ?? null,
        b: vb ?? null,
        delta,
        delta_pct: pct != null ? Math.round(pct * 10) / 10 : null,
      })
    }
  }
  const ranked = rows.filter(r => r.delta_pct != null).sort((a, b) => Math.abs(b.delta_pct) - Math.abs(a.delta_pct))
  const primary = ranked.length ? ranked[0] : null
  let confidence
  if (primary && Math.abs(primary.delta_pct || 0) >= 25) confidence = 'High'
  else if (primary) confidence = 'Medium'
  else confidence = 'Low'
  return {
    ok: true,
    message: `Compared ${taskA} vs ${taskB} across ${wanted.length} metric group(s)`,
    task_a: taskA,
    task_b: taskB,
    rows,
    primary_difference: primary,
    confidence,
    suggested_tools: [
      { name: 'correlate_events', arguments: { task: taskA }, reason: `Timeline for ${taskA}` },
      { name: 'correlate_events', arguments: { task: taskB }, reason: `Timeline for ${taskB}` },
    ],
  }
}

const MERMAID_LABEL_STRIP_RE = /["[\]{}()|]/g

function mermaidSafeLabel(text, limit = 96) {
  const cleaned = String(text ?? '').replace(/\n/g, ' ').replace(MERMAID_LABEL_STRIP_RE, '').trim()
    .replace(/\s+/g, ' ')
  return (cleaned || 'Step').slice(0, limit)
}

/**
 * Render a root-cause chain + hypotheses as a mermaid `graph TD` snippet.
 * Kept in sync with btf_viewer_pkg/ai_investigation.py investigation_tree_mermaid.
 */
export function investigationTreeMermaid(chain = [], hypotheses = []) {
  const chainItems = (chain || []).filter(c => c && typeof c === 'object')
  const hypItems = (hypotheses || []).filter(h => h && typeof h === 'object')
  if (!chainItems.length && !hypItems.length) return ''
  const lines = ['graph TD']
  const nodeIds = []
  chainItems.forEach((step, i) => {
    const nid = `S${i}`
    const label = mermaidLabelWithTime(step.label || `Step ${i + 1}`, step.time)
    lines.push(`${nid}[${label}]`)
    nodeIds.push(nid)
  })
  for (let i = 1; i < nodeIds.length; i++) {
    lines.push(`${nodeIds[i - 1]} --> ${nodeIds[i]}`)
  }
  const anchor = nodeIds[0] || null
  hypItems.forEach((h, j) => {
    const nid = `H${j}`
    const label = mermaidSafeLabel(h.hypothesis || `Hypothesis ${j + 1}`)
    lines.push(`${nid}(${label})`)
    if (anchor) lines.push(`${anchor} --> ${nid}`)
  })
  return lines.join('\n')
}

/** Text meter for the AI Evidence Score, e.g. `████████░░ 82%`. */
export function evidenceScoreBar(score, width = 10) {
  const pct = Math.max(0, Math.min(100, roundHalfEven(Number(score) || 0)))
  const filled = Math.max(0, Math.min(width, roundHalfEven(width * pct / 100)))
  return '█'.repeat(filled) + '░'.repeat(width - filled) + ` ${pct}%`
}

/**
 * Heuristic 0-100 "AI Evidence Score" for an investigation conclusion.
 * NOT a statistical confidence interval — see
 * btf_viewer_pkg/ai_investigation.py compute_evidence_score for the factor
 * list (kept in sync here).
 */
export function computeEvidenceScore(evidence = [], {
  alternatives = [], evidenceChain = '', checks = [],
} = {}) {
  const ev = (evidence || []).filter(e => e && typeof e === 'object')
  const alts = (alternatives || []).filter(a => a && typeof a === 'object')
  const chks = supportingChecks(checks)
  const chainText = String(evidenceChain || '').trim()
  const breakdown = []
  let score = 0

  const hasTimes = ev.some(e => e.time != null)
  if (hasTimes) {
    score += 40
    breakdown.push({ label: 'Direct evidence times (jump:TIME)', delta: 40 })
  }

  const kinds = new Set()
  for (const e of ev) {
    const label = String(e.label || '')
    if (label.includes(':')) {
      const kind = label.split(':', 1)[0].trim().toLowerCase()
      if (kind) kinds.add(kind)
    }
  }
  const hasTimelineCorr = kinds.size >= 2 || !!chainText
  if (hasTimelineCorr) {
    score += 25
    breakdown.push({ label: 'Timeline correlation', delta: 25 })
  }

  if (chks.length) {
    score += 15
    breakdown.push({ label: 'Metric correlation', delta: 15 })
  }

  const untested = alts.filter(a => {
    const s = String(a.status || '').toLowerCase()
    return (
      s === 'untested'
      || s === 'need_evidence'
      || s === 'needs_evidence'
      || s === ''
    )
  })
  if (untested.length) {
    const penalty = Math.min(15, 5 * untested.length)
    score -= penalty
    breakdown.push({ label: `${untested.length} alternative(s) untested`, delta: -penalty })
  }

  if (!ev.length && !chainText) {
    score -= 10
    breakdown.push({ label: 'Missing direct evidence', delta: -10 })
  }

  score = Math.max(0, Math.min(100, score))
  const quality = evidenceQualityFromScore(score, breakdown)
  return {
    score,
    label: 'AI Evidence Score — heuristic',
    bar: evidenceScoreBar(score),
    breakdown,
    quality,
  }
}

export function buildRootCauseChain(finding) {
  if (!finding) return []
  const title = String(finding.title || '')
  const text = String(finding.text || '')
  const blob = `${title} ${text}`.toLowerCase()
  const task = String(finding.task || '') || guessTaskName(text)
  const steps = []
  const add = (label, detail = '', kind = 'step') => {
    steps.push({ kind, label, detail, task })
  }
  add(`Finding: ${title || finding.id || 'unknown'}`, text.slice(0, 240), 'finding')
  if (task) add(`Focus task ${task}`, 'Extracted from finding text', 'task')
  if (/block|latency|dispatch/.test(blob)) {
    add('Off-CPU gap', 'Inspect Off-CPU Gap + STI wait')
    add('Synchronization hold', 'Check mutex/semaphore owner')
  }
  if (/inversion|l\/m\/h|inherit/.test(blob)) {
    add('Priority relationship', 'L/M/H or inherit episode')
    add('Likely priority inversion', 'High confidence if PI episodes align', 'cause')
  }
  if (/migrat|thrash|bounc/.test(blob)) {
    add('Core migration / thrash', 'Corridor + migration rate')
    add('Likely affinity / lock bounce', '', 'cause')
  }
  if (/wcet|spike|execution|cpu/.test(blob)) {
    add('Execution / max-slice spike', 'Jump to Max slice')
    add('Likely long critical section or preemption stretch', '', 'cause')
  }
  if (/deadline|budget/.test(blob)) {
    add('Deadline / budget breach', '', 'cause')
  }
  if (/tick|missed/.test(blob)) {
    add('Tick health / missed ticks', '', 'cause')
  }
  if (!steps.some(s => s.kind === 'cause')) {
    add('Needs metric drill-down', 'Call correlate_events / query_raw_metric', 'cause')
  }
  add('Verify on timeline', 'set_cursors + zoom_to_range + highlight_task', 'ui')
  return steps
}

/** `total`: how many events there are, if `events` does not hold all of them. */
export function buildCorrelationTimeline(events, {
  task = '', aroundTime = null, window = 0, limit = 40, total = 0,
} = {}) {
  const lim = Math.max(1, Math.min(80, Number(limit) || 40))
  let rows = []
  for (const ev of events || []) {
    if (!ev || typeof ev !== 'object') continue
    const t = Number(ev.time)
    if (!Number.isFinite(t)) continue
    const row = {
      time: t,
      kind: String(ev.kind || ev.metric || 'event'),
      detail: String(ev.detail || ev.note || ev.event || ''),
      task: String(ev.task || task || ''),
      core: ev.core || '',
      start: ev.start != null ? ev.start : t,
      stop: ev.stop,
      duration: ev.duration ?? ev.gap,
    }
    if (row.stop == null && row.duration != null) {
      const d = Number(row.duration)
      if (Number.isFinite(d)) row.stop = t + d
    }
    rows.push(row)
  }
  rows.sort((a, b) => a.time - b.time)
  if (aroundTime != null && window && window > 0) {
    rows = rows.filter(r => eventDistance(r, Number(aroundTime)) <= Number(window))
  }
  const count = Math.max(rows.length, total)
  const truncated = count > Math.min(rows.length, lim)
  if (truncated && aroundTime != null) {
    // The nearest events are the ones that were asked for.
    const at = Number(aroundTime)
    rows.sort((a, b) => eventDistance(a, at) - eventDistance(b, at) || a.time - b.time)
    rows = rows.slice(0, lim).sort((a, b) => a.time - b.time)
  }
  rows = rows.slice(0, lim)
  const kinds = new Set(rows.map(r => r.kind))
  let score = 0
  if (rows.length) {
    score = Math.min(0.99, 0.35 + 0.12 * Math.max(0, kinds.size - 1) + 0.01 * Math.min(40, rows.length))
  }
  const suggested = []
  if (rows.length) {
    const t0 = rows[0].time
    const t1 = rows[rows.length - 1].time
    suggested.push({
      name: 'set_cursors',
      arguments: { timestamps: t1 !== t0 ? [t0, t1] : [t0] },
      reason: 'Bracket correlated window',
    })
    if (t1 > t0) {
      const pad = Math.max(1.0, (t1 - t0) * 0.05)
      suggested.push({
        name: 'zoom_to_range',
        arguments: { start_time: t0 - pad, end_time: t1 + pad },
        reason: 'Focus correlated range',
      })
    }
    if (task) {
      suggested.push({
        name: 'highlight_task',
        arguments: { task_name_or_id: task },
        reason: 'Highlight focus task',
      })
    }
  }
  return {
    ok: true,
    message: (
      `${count} correlated event(s) for ${task || 'scope'}`
      + (truncated ? ' (truncated)' : '')
    ),
    task,
    around_time: aroundTime,
    window,
    events: rows,
    count,
    correlation: Math.round(score * 100) / 100,
    kinds: [...kinds].sort(),
    truncated,
    suggested_tools: suggested,
  }
}

const REGRESSION_TYPE_BY_METRIC = {
  migrations: 'migration',
  migrated_tasks: 'migration',
  load_balance_score: 'load_balance',
  load_balance_sigma: 'load_balance',
  missed_ticks: 'scheduling',
  tick_health: 'scheduling',
  context_switches: 'scheduling',
  blocking_max_us: 'synchronization',
  response_us: 'synchronization',
  wcet_us: 'execution',
  exec_max_us: 'execution',
}

const REGRESSION_TYPE_KEYWORDS = [
  ['migrat', 'migration'],
  ['load_balance', 'load_balance'],
  ['load balance', 'load_balance'],
  ['tick', 'scheduling'],
  ['context_switch', 'scheduling'],
  ['mutex', 'synchronization'],
  ['block', 'synchronization'],
  ['inversion', 'synchronization'],
  ['inherit', 'synchronization'],
  ['wcet', 'execution'],
  ['exec', 'execution'],
  ['cpu', 'execution'],
]

export function classifyRegressionType(checks = [], primary = null) {
  const typeFor = (check) => {
    if (!check || typeof check !== 'object') return ''
    const mid = String(check.id || '').trim().toLowerCase()
    if (REGRESSION_TYPE_BY_METRIC[mid]) return REGRESSION_TYPE_BY_METRIC[mid]
    const blob = `${check.id || ''} ${check.label || ''}`.toLowerCase()
    for (const [kw, rtype] of REGRESSION_TYPE_KEYWORDS) {
      if (blob.includes(kw)) return rtype
    }
    return ''
  }
  let rtype = typeFor(primary)
  if (rtype) return rtype
  for (const c of checks || []) {
    if (c && c.status === 'fail') {
      rtype = typeFor(c)
      if (rtype) return rtype
    }
  }
  return 'unknown'
}

export function comparePerformanceMetrics(baselineA, candidateB, {
  labelA = 'A', labelB = 'B',
} = {}) {
  // Public contract: first arg is Baseline A (Trace A), second is Candidate B
  // (Trace B). Verdicts describe Candidate B relative to Baseline A, so the
  // low-level gate runs as evaluateRegression(candidateB, baselineA). The
  // displayed table delta stays A - B.
  const snapBase = baselineA && 'metrics' in (baselineA || {})
    ? baselineA
    : { metrics: { ...(baselineA || {}) } }
  const snapCand = candidateB && 'metrics' in (candidateB || {})
    ? candidateB
    : { metrics: { ...(candidateB || {}) } }
  const result = evaluateRegression(snapCand, snapBase)
  let primary = (result.checks || []).find(c => c.status === 'fail') || null
  if (!primary) primary = (result.checks || []).find(c => c.status === 'pass') || null
  const confidence = primary && primary.status === 'fail'
    ? 'High'
    : (primary ? 'Medium' : 'Low')
  const regressionType = classifyRegressionType(result.checks, primary)
  return {
    ok: true,
    message: String(result.summary || 'compared'),
    label_a: labelA,
    label_b: labelB,
    baseline_a: { ...(snapBase.metrics || {}) },
    candidate_b: { ...(snapCand.metrics || {}) },
    failed: !!result.failed,
    checks: result.checks || [],
    primary_regression: primary,
    confidence,
    regression_type: regressionType,
    evidence_quality: primary ? 'Directly observed' : 'Insufficient evidence',
    suggested_tools: [
      { name: 'investigate', arguments: {}, reason: 'Drill into top finding' },
      { name: 'correlate_events', arguments: {}, reason: 'Timeline correlation' },
    ],
    report: formatRegressionReport(result, {
      title: `${labelA} vs ${labelB}`, aRole: 'baseline',
    }),
  }
}

/**
 * Canonicalise a compare_performance / Trace Compare payload into the public
 * A/B direction: `baseline_a` is Baseline A (Trace A), `candidate_b` is
 * Candidate B (Trace B). Reads current `baseline_a` / `candidate_b` fields and
 * older `baseline` / `candidate` or `a` / `b` shapes, optionally nested under a
 * `data` envelope.
 */
export function normalizeComparePayload(payload) {
  let d = payload && typeof payload === 'object' ? payload : {}
  if (d.data && typeof d.data === 'object'
    && !(d.checks || d.baseline_a || d.candidate_b)) {
    d = d.data
  }
  const metrics = (v) => {
    if (!v || typeof v !== 'object') return {}
    if (v.metrics && typeof v.metrics === 'object') return { ...v.metrics }
    const out = { ...v }
    delete out.metrics
    return out
  }
  let baselineA = d.baseline_a
  if (baselineA == null) baselineA = d.baseline != null ? d.baseline : d.a
  let candidateB = d.candidate_b
  if (candidateB == null) candidateB = d.candidate != null ? d.candidate : d.b
  return {
    baseline_a: metrics(baselineA),
    candidate_b: metrics(candidateB),
    label_a: String(d.label_a || 'A'),
    label_b: String(d.label_b || 'B'),
    checks: Array.isArray(d.checks) ? d.checks : [],
    failed: !!d.failed,
    primary_regression: d.primary_regression || null,
  }
}

const REPORT_TYPES = new Set([
  'executive', 'performance', 'root_cause', 'regression',
  'optimization', 'bug', 'ci',
])

function openStatisticsNextCheck(finding) {
  if (!finding || typeof finding !== 'object') return ''
  const inspect = String(finding.inspect || '').trim()
  const task = String(finding.task || '').trim()
  const fid = String(finding.id || '').trim()
  const sid = findingStatsSection(fid)
  let label
  if (inspect && task) {
    const section = inspect.split(' (', 2)[0].trim() || inspect
    label = `Open ${section} → ${task}`
  } else if (inspect) {
    const section = inspect.split(' (', 2)[0].trim() || inspect
    label = `Open ${section}`
  } else if (task) {
    label = `Open Statistics → ${task}`
  } else {
    return ''
  }
  if (sid) return `[${label}](btfstats:section/${sid})`
  return label
}

export function generateStructuredReport(findings, {
  reportType = 'performance', focusId = '', compare = null,
} = {}) {
  let rtype = String(reportType || 'performance').trim().toLowerCase().replace(/-/g, '_')
  if (!REPORT_TYPES.has(rtype)) rtype = 'performance'
  const items = enrichFindingsWithIds(findings)
  const focus = items.length ? resolveFinding(items, focusId) : null
  const anomalies = detectAnomalies(items, { limit: 8 })
  const chain = focus ? buildRootCauseChain(focus) : []
  const titleMap = {
    executive: 'Executive summary',
    performance: 'Performance analysis',
    root_cause: 'Root-cause analysis',
    regression: 'Regression report',
    optimization: 'Optimization report',
    bug: 'Bug report',
    ci: 'CI report',
  }
  const heading = titleMap[rtype] || 'Performance analysis'
  const lines = [`# ${heading}`, '']
  if (focus) {
    lines.push(
      '## Summary',
      `**${focus.title}** (${focus.severity})`,
      '',
      String(focus.text || ''),
      '',
    )
  } else {
    lines.push('## Summary', 'No single focus finding; ranked anomalies below.', '')
  }
  lines.push('## Evidence')
  for (const a of (anomalies.anomalies || []).slice(0, 6)) {
    lines.push(`${a.rank}. [${a.band}] ${a.title} — ${a.id}`)
  }
  lines.push('')
  if (chain.length) {
    lines.push('## Root cause chain')
    for (const step of chain) {
      lines.push(`- **${step.label}**: ${step.detail || ''}`.trimEnd())
    }
    lines.push('')
  }
  if (compare) {
    lines.push('## Comparison')
    lines.push(String(compare.report || compare.message || '').replace(/\s+$/, ''))
    lines.push('')
    const primary = compare.primary_regression
    if (primary) {
      lines.push(
        `Primary: ${primary.label} — ${primary.detail} `
        + `(confidence ${compare.confidence})`,
      )
      lines.push('')
    }
  }
  lines.push(
    '## Confidence',
    'Medium — structured from Analysis Findings; confirm with tool evidence.',
    '',
    '## Next check',
  )
  const openLine = openStatisticsNextCheck(focus)
  if (openLine) lines.push(`- ${openLine}`)
  lines.push(
    '- Place cursors / zoom on the worst episode (`set_cursors`, `zoom_to_range`).',
    '- Highlight the focus task and verify on the timeline.',
    '- Re-run Trace Compare or `compare_performance` after a fix.',
    '',
  )
  const md = lines.join('\n')
  return {
    ok: true,
    message: `${heading} (${items.length} findings)`,
    report_type: rtype,
    title: heading,
    markdown: md,
    sections: {
      summary: (focus || {}).text || '',
      findings: anomalies.anomalies || [],
      root_cause_chain: chain,
      compare,
    },
    suggested_tools: [
      {
        name: 'export_report',
        arguments: { format: 'html' },
        reason: 'Save HTML with diagrams and GUI state',
      },
    ],
  }
}

// --- Phase 2 / 3 helpers -------------------------------------------------

const BOOKMARK_KINDS = {
  root_cause: ['🔴', 'Root cause'],
  evidence: ['🟠', 'Important evidence'],
  correlated: ['🟡', 'Correlated event'],
  reference: ['🟢', 'Normal reference'],
}

export function checkTaskBudgets(metricsByTask, budgets = null) {
  const budMap = { ...(budgets || {}) }
  const rows = []
  let violations = 0
  for (const item of metricsByTask || []) {
    if (!item || typeof item !== 'object') continue
    const task = String(item.task || '').trim()
    if (!task) continue
    let bud = budMap[task] || budMap[task.split('[', 1)[0]]
    if (!bud || typeof bud !== 'object') bud = {}
    const checks = []
    for (const [key, label] of [
      ['wcet_us', 'WCET'],
      ['response_us', 'Response'],
      ['deadline_us', 'Deadline'],
      ['exec_max_us', 'Exec Max'],
      ['blocking_max_us', 'Blocking Max'],
    ]) {
      const measured = item[key]
      let limit = key in bud ? bud[key] : bud[key.replace('_max', '')]
      if (measured == null) continue
      const mval = Number(measured)
      if (!Number.isFinite(mval)) continue
      let status = 'info'
      let detail = `${mval} µs`
      if (limit != null) {
        const lim = Number(limit)
        if (Number.isFinite(lim) && lim > 0) {
          const pct = 100.0 * (mval - lim) / lim
          if (mval > lim) {
            status = 'fail'
            violations += 1
            detail = `${mval} / ${lim} µs (+${pct.toFixed(1)}%)`
          } else {
            status = 'pass'
            detail = `${mval} / ${lim} µs`
          }
        }
      }
      checks.push({ metric: key, label, status, detail })
    }
    if (checks.length) rows.push({ task, checks })
  }
  return {
    ok: true,
    message: rows.length
      ? `${rows.length} task budget row(s), ${violations} violation(s)`
      : 'No budget metrics to check',
    tasks: rows,
    violations,
    budgets_applied: Object.keys(budMap).length > 0,
  }
}

export function buildOptimizationAdvice(findings, { limit = 5 } = {}) {
  const lim = Math.max(1, Math.min(20, Number(limit) || 5))
  const items = enrichFindingsWithIds(findings)
  const ranked = detectAnomalies(items, { limit: lim })
  const ideas = []
  for (const a of ranked.anomalies || []) {
    const blob = `${a.title} ${a.text}`.toLowerCase()
    const task = a.task || ''
    if (/migrat|thrash|bounc/.test(blob)) {
      ideas.push({
        title: `Pin / affinity for ${task || 'hot migrator'}`,
        expected_impact: 'High',
        risk: 'Low',
        why: a.text || a.title,
        evidence_finding: a.id,
      })
    } else if (/inversion|mutex|block/.test(blob)) {
      ideas.push({
        title: 'Reduce shared-lock contention / shorten critical section',
        expected_impact: 'High',
        risk: 'Medium',
        why: a.text || a.title,
        evidence_finding: a.id,
      })
    } else if (/wcet|spike|cpu/.test(blob)) {
      ideas.push({
        title: `Profile and trim long slices on ${task || 'hot task'}`,
        expected_impact: 'Medium',
        risk: 'Medium',
        why: a.text || a.title,
        evidence_finding: a.id,
      })
    } else if (/load|balance/.test(blob)) {
      ideas.push({
        title: 'Rebalance task placement across cores',
        expected_impact: 'Medium',
        risk: 'Low',
        why: a.text || a.title,
        evidence_finding: a.id,
      })
    } else {
      ideas.push({
        title: `Investigate ${a.title}`,
        expected_impact: 'Medium',
        risk: 'Low',
        why: a.text || '',
        evidence_finding: a.id,
      })
    }
    if (ideas.length >= lim) break
  }
  return {
    ok: true,
    message: `${ideas.length} optimization idea(s)`,
    recommendations: ideas,
    disclaimer: 'Simulation / estimate — not measured RTOS behavior',
  }
}

const REGRESSION_CLASSIFICATION_MAP = {
  migrations: 'thrashing',
  migrated_tasks: 'thrashing',
  load_balance: 'load_imbalance',
  missed_ticks: 'tick_health',
}

const REGRESSION_CLASSIFICATION_LABELS = {
  thrashing: 'Core thrashing / migration regression',
  load_imbalance: 'Load balance regression',
  tick_health: 'Tick health regression',
  unclassified: 'Unclassified regression',
  none: 'No regression',
}

export function classifyRegression(primary) {
  if (!primary) return 'none'
  return REGRESSION_CLASSIFICATION_MAP[String(primary.id || '')] || 'unclassified'
}

export function explainRegression(compare, findings = null) {
  const cmp = { ...(compare || {}) }
  const primary = cmp.primary_regression || {}
  const failed = !!cmp.failed
  const labelA = cmp.label_a || 'A'
  const labelB = cmp.label_b || 'B'
  const classification = classifyRegression(failed ? primary : null)
  const regressionType = String(
    cmp.regression_type || classifyRegressionType(cmp.checks, primary),
  )
  let causalChain = []
  if (primary && (primary.label || primary.detail)) {
    causalChain = buildRootCauseChain({
      id: 'regression_primary',
      title: `Regression: ${primary.label}`,
      text: `${primary.label} changed — ${primary.detail}`,
      severity: failed ? 'error' : 'info',
    })
  }
  const lines = [
    `# Regression explanation — ${labelA} vs ${labelB}`,
    '',
    String(cmp.message || (failed ? 'REGRESSION DETECTED' : 'No regression')),
    '',
  ]
  if (primary && (primary.label || primary.detail)) {
    lines.push(
      '## Primary change',
      `**${primary.label}**: ${primary.detail}`,
      `Candidate=${primary.candidate}, Baseline=${primary.baseline}`,
      '',
    )
  }
  lines.push('## Supporting checks')
  for (const c of cmp.checks || []) {
    const mark = { pass: '✓', fail: '✗', skip: '·' }[c.status] || '?'
    lines.push(`- ${mark} ${c.label}: ${c.detail}`)
  }
  lines.push('')
  lines.push(
    '## Classification',
    REGRESSION_CLASSIFICATION_LABELS[classification] || 'Unclassified regression',
    '',
  )
  if (causalChain.length) {
    lines.push('## Causal chain')
    for (const step of causalChain) {
      lines.push(`- **${step.label}**: ${step.detail || ''}`.trimEnd())
    }
    lines.push('')
  }
  const anomalies = findings
    ? detectAnomalies(findings, { limit: 5 })
    : { anomalies: [] }
  if (anomalies.anomalies?.length) {
    lines.push('## Related findings on candidate')
    for (const a of anomalies.anomalies.slice(0, 5)) {
      lines.push(`- [${a.band}] ${a.title} (\`${a.id}\`)`)
    }
    lines.push('')
  }
  const conf = cmp.confidence || (failed ? 'High' : 'Medium')
  lines.push(
    '## Confidence',
    `${conf} — ${cmp.evidence_quality || 'Directly observed metric deltas'}`,
    '',
  )
  const suggestedTools = [
    { name: 'correlate_events', arguments: {}, reason: 'Timeline for worst metric' },
    { name: 'investigate', arguments: {}, reason: 'Root-cause chain' },
  ]
  if (classification === 'thrashing') {
    suggestedTools.push({
      name: 'optimize_experiment', arguments: {},
      reason: 'Rank pin / affinity candidates for the thrashing task',
    })
  } else if (classification === 'load_imbalance') {
    suggestedTools.push({
      name: 'analyze_traces', arguments: {},
      reason: 'Rank all loaded traces by scheduling behavior',
    })
  } else if (classification === 'tick_health') {
    suggestedTools.push({
      name: 'check_budget', arguments: {},
      reason: 'Verify WCET/response/deadline budgets after tick regressions',
    })
  }
  return {
    ok: true,
    message: failed ? 'Regression explained' : 'No regression to explain',
    failed,
    markdown: lines.join('\n'),
    primary_regression: primary,
    classification,
    regression_type: regressionType,
    causal_chain: causalChain,
    confidence: conf,
    suggested_tools: suggestedTools,
  }
}

export function formatBookmarkLabel(kind, note = '') {
  let key = String(kind || 'evidence').trim().toLowerCase().replace(/-/g, '_').replace(/ /g, '_')
  if (['root', 'cause', 'rca'].includes(key)) key = 'root_cause'
  if (['corr', 'related'].includes(key)) key = 'correlated'
  if (['ok', 'normal', 'ref'].includes(key)) key = 'reference'
  const [emoji, role] = BOOKMARK_KINDS[key] || BOOKMARK_KINDS.evidence
  const n = String(note || '').trim()
  if (n) return `${emoji} ${role}: ${n}`.slice(0, 240)
  return `${emoji} ${role}`
}

export function buildInvestigationReplay({
  finding = null,
  plan = null,
  toolsRun = null,
  conclusion = '',
  evidenceTimes = null,
  traceName = '',
  scope = '',
  queries = null,
  evidence = null,
  confidence = '',
  alternatives = null,
  timestamp = '',
} = {}) {
  const tools = (toolsRun || []).map(t => String(t)).filter(Boolean)
  let planOut = plan || defaultInvestigationPlan(
    `Investigate: ${(finding || {}).title || 'finding'}`,
  )
  if (tools.length) planOut = markPlanStepsFromTools(planOut, tools)
  const steps = (planOut.steps || []).map(s => ({
    id: s.id,
    label: s.label,
    status: s.status,
  }))
  const times = []
  for (const t of evidenceTimes || []) {
    const n = Number(t)
    if (Number.isFinite(n)) times.push(n)
  }
  const suggested = []
  if (times.length) {
    suggested.push({
      name: 'set_cursors',
      arguments: { timestamps: times.slice(0, 8) },
      reason: 'Replay evidence cursors',
    })
  }
  suggested.push({
    name: 'generate_report',
    arguments: { report_type: 'root_cause' },
    reason: 'Save structured RCA',
  })
  return {
    ok: true,
    message: 'Investigation replay',
    trace_name: String(traceName || ''),
    scope: String(scope || ''),
    finding: finding
      ? { id: finding.id, title: finding.title, severity: finding.severity }
      : null,
    steps,
    tools_run: tools,
    queries: (queries || []).filter(q => q && typeof q === 'object').map(q => ({ ...q })),
    evidence: (evidence || []).filter(e => e && typeof e === 'object').map(e => ({ ...e })),
    conclusion: String(conclusion || '').trim(),
    confidence: String(confidence || '').trim(),
    alternatives: (alternatives || []).filter(a => a && typeof a === 'object').map(a => ({ ...a })),
    evidence_times: times.slice(0, 20),
    timestamp: String(timestamp || '').trim(),
    suggested_tools: suggested,
  }
}

export function buildInvestigationPackage({
  traceName = '',
  scope = '',
  finding = null,
  plan = null,
  toolsRun = null,
  queries = null,
  evidence = null,
  conclusion = '',
  confidence = '',
  alternatives = null,
  evidenceTimes = null,
  timestamp = '',
} = {}) {
  const pkg = buildInvestigationReplay({
    finding,
    plan,
    toolsRun,
    conclusion,
    evidenceTimes,
    traceName,
    scope,
    queries,
    evidence,
    confidence,
    alternatives,
    timestamp,
  })
  pkg.schema = 'btf-investigation-package'
  pkg.version = 1
  return pkg
}

export function estimateWhatIf({
  change = '',
  task = '',
  findings = null,
  baselineMetrics = null,
} = {}) {
  const changeS = String(change || '').trim()
  const taskS = String(task || '').trim()
  const blob = whatIfWords(changeS, taskS)
  const items = findings || []
  const focus = items.length
    ? resolveFinding(enrichFindingsWithIds(items), '')
    : null
  let effect = '≈'
  let reason = 'Insufficient correlated evidence for a directional estimate'
  let confidence = 'Low'  // desktop default on the neutral path
  if (WHAT_IF_PIN_RE.test(blob) || /(?<![a-z])cores?(?![a-z])/.test(blob)) {
    effect = '↓ migrations / cache miss risk'
    reason = 'Affinity reduces cross-core bounce when thrashing dominates'
    confidence = 'Medium'
  } else if (/priorit/.test(blob)) {
    effect = '↓ blocking wait for higher-priority waiter (risk: starve lower)'
    reason = 'Priority changes alter preemption and inherit geometry'
    confidence = 'Medium'
  } else if (WHAT_IF_LOCK_RE.test(blob)) {
    effect = '↓ blocking Max / response'
    reason = 'Shorter hold times cut waiters\' off-CPU gaps'
    confidence = 'Medium'
  } else if (/migrat/.test(blob)) {
    effect = '↓ migration rate; ≈ WCET if CPU-bound'
    reason = 'Migration cost is overhead, not always payload'
    confidence = 'Medium'
  }
  return {
    ok: true,
    message: 'What-if estimate (not measured)',
    disclaimer: 'Simulation / estimate — not measured RTOS behavior',
    change: changeS,
    task: taskS,
    estimated_effect: effect,
    reason,
    confidence,
    evidence_quality: 'Possible explanation',
    related_finding: focus ? focus.id : null,
    baseline_metrics: baselineMetrics || {},
    suggested_tools: [
      { name: 'optimize', arguments: {}, reason: 'Evidence-backed mitigations' },
      {
        name: 'correlate_events',
        arguments: taskS ? { task: taskS } : {},
        reason: 'Verify correlated window',
      },
    ],
  }
}

export function analyzeMultiTraces(snapshots) {
  const rows = []
  for (const snap of snapshots || []) {
    if (!snap || typeof snap !== 'object') continue
    const name = String(snap.name || snap.label || `trace${rows.length}`)
    const metrics = snap.metrics && typeof snap.metrics === 'object'
      ? snap.metrics
      : snap
    const mig = metrics.migrations
    const score = metrics.load_balance_score
    const missed = metrics.missed_ticks
    const rankKey = [
      -(score != null ? Number(score) : 0),
      mig != null ? Number(mig) : 0,
      missed != null ? Number(missed) : 0,
    ]
    rows.push({
      name,
      metrics: {
        migrations: mig,
        load_balance_score: score,
        missed_ticks: missed,
        migrated_tasks: metrics.migrated_tasks,
        context_switches: metrics.context_switches,
      },
      _key: rankKey,
    })
  }
  rows.sort((a, b) => {
    for (let i = 0; i < 3; i++) {
      if (a._key[i] !== b._key[i]) return a._key[i] - b._key[i]
    }
    return 0
  })
  rows.forEach((r, i) => {
    r.rank = i + 1
    delete r._key
  })
  const best = rows.length ? rows[0].name : null
  return {
    ok: true,
    message: rows.length ? `Ranked ${rows.length} trace(s); best≈${best}` : 'No traces',
    ranking: rows,
    best,
    suggested_tools: [
      { name: 'compare_performance', arguments: {}, reason: 'Pairwise A vs B deltas' },
      { name: 'regression_explain', arguments: {}, reason: 'Explain primary regression' },
    ],
  }
}

// --- Heuristic what-if simulator / optimization experiments ---------------

// The core to pin to, the surest wording first ("from core 0 to core 1" → 1).
// Any other number is a percentage, a time or a part of a task's name.
// Same patterns as desktop _WHAT_IF_CORE_RES.
const WHAT_IF_CORE_RES = [
  /\b(?:to|on|onto)\s+(?:core|cpu|c)?[_\s#-]*(\d+)\b(?!\s*(?:%|cores\b)|\.\d)/,
  /(?<![a-z])(?:core|cpu)[_\s#-]*(\d+)\b/,
  /\bc(\d+)\b/,
]
// Whole words: "spinlock" is not "pin", "clock" is not "lock".
const WHAT_IF_PIN_RE = /affin|(?<![a-z])(?:(?:re)?pin(?:s|ned|ning)?|bind(?:s|ing)?|stick(?:s|ing|y)?)(?![a-z])/
const WHAT_IF_LOCK_RE = /mutex|contention|critical|(?<![a-z])(?:spin|dead|rw|b)?lock(?:s|ed|ing)?(?![a-z])/

/** `change` in lower case without the names of tasks: "Ping[5]" is not "pin". */
function whatIfWords(change, task = '') {
  const low = String(change || '').trim().toLowerCase()
  const name = String(task || '').trim().toLowerCase()
  let out = name.includes('[') ? low.replaceAll(name, ' ') : low
  out = out.replace(/[\p{L}_][\p{L}\p{N}_.-]*\[[^\]]+\]/gu, ' ')
  const base = name.split('[', 1)[0].trim()
  if (out === low && base && !/^\d+$/.test(base)) {
    // Named without its id. The first word is the verb: "pin to core 1".
    const word = base.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    const re = new RegExp(`(?<![\\p{L}\\p{N}_])${word}(?![\\p{L}\\p{N}_])`, 'gu')
    const last = [...low.matchAll(re)].at(-1)
    if (last?.index > 0) out = `${low.slice(0, last.index)} ${low.slice(last.index + last[0].length)}`
  }
  return out
}

/** The reduction that a change names in %, as a fraction; 50% without one. */
function whatIfFactor(words) {
  const m = words.match(/(\d+(?:\.\d+)?)\s*%/)
  return m ? Math.max(0.05, Math.min(0.95, Number(m[1]) / 100)) : 0.5
}

function giniLocal(values) {
  const vals = (values || []).map(Number).filter(v => Number.isFinite(v))
  const n = vals.length
  if (n < 2) return 0
  const total = vals.reduce((a, b) => a + b, 0)
  if (total <= 0) return 0
  const sorted = [...vals].sort((a, b) => a - b)
  let cumsum = 0
  let giniNum = 0
  for (const v of sorted) {
    cumsum += v
    giniNum += cumsum
  }
  const gini = (n + 1) / n - (2 * giniNum) / (n * total)
  return Math.max(0, Math.min(1, gini))
}

function loadBalanceScoreFromPcts(pcts) {
  return Math.max(0, 100 * (1 - giniLocal(pcts)))
}

export function parseWhatIfChange(change, task = '') {
  const text = String(change || '').trim()
  let taskS = String(task || '').trim()
  const blob = whatIfWords(text, taskS)
  const action = { kind: 'unknown', task: taskS, raw: text }
  if (WHAT_IF_PIN_RE.test(blob)) {
    action.kind = 'pin'
    const m = WHAT_IF_CORE_RES.map(re => blob.match(re)).find(Boolean)
    // null: choose later from slices
    action.core = m ? Number(m[1]) : null
  } else if (/priorit/.test(blob)) {
    action.kind = 'priority'
    action.direction = /raise|increase|higher|boost|\bup\b/.test(blob)
      ? 'up'
      : (/lower|decrease|reduce|\bdown\b/.test(blob) ? 'down' : 'up')
  } else if (WHAT_IF_LOCK_RE.test(blob)) {
    action.kind = 'reduce_contention'
    action.factor = whatIfFactor(blob)
  } else if (/migrat/.test(blob)) {
    action.kind = 'reduce_migration'
    action.factor = whatIfFactor(blob)
  }
  if (!action.task) action.task = guessTaskInProse(text)
  return action
}

function dominantCoreFromSlices(slices) {
  const byCore = {}
  for (const sl of slices || []) {
    const core = String(sl?.core || '').trim()
    if (!core) continue
    const dur = Number(sl?.duration || 0)
    byCore[core] = (byCore[core] || 0) + Math.max(0, Number.isFinite(dur) ? dur : 0)
  }
  const keys = Object.keys(byCore)
  if (!keys.length) return null
  const best = keys.sort((a, b) => byCore[b] - byCore[a])[0]
  const m = String(best).match(/(\d+)/)
  return m ? Number(m[1]) : null
}

function quietestCore(coreUtils) {
  let bestCore = null
  let bestPct = null
  for (const row of coreUtils || []) {
    let name
    let pct
    if (Array.isArray(row) && row.length >= 2) {
      ;[name, pct] = row
    } else if (row && typeof row === 'object') {
      name = row.core || row.name
      pct = row.pct ?? row.util
    } else continue
    const p = Number(pct)
    if (!Number.isFinite(p)) continue
    const m = String(name).match(/(\d+)/)
    if (!m) continue
    const c = Number(m[1])
    if (bestPct == null || p < bestPct) {
      bestPct = p
      bestCore = c
    }
  }
  return bestCore
}

function coreUtilMap(coreUtils) {
  const out = {}
  for (const row of coreUtils || []) {
    let name
    let pct
    if (Array.isArray(row) && row.length >= 2) {
      ;[name, pct] = row
    } else if (row && typeof row === 'object') {
      name = row.core || row.name
      pct = row.pct ?? row.util
    } else continue
    const m = String(name).match(/(\d+)/)
    if (!m) continue
    const p = Number(pct)
    if (!Number.isFinite(p)) continue
    out[Number(m[1])] = p
  }
  return out
}

export function simulateWhatIf({
  change = '',
  task = '',
  slices = null,
  migrations = null,
  blockingGaps = null,
  coreUtils = null,
  findings = null,
} = {}) {
  const sliceList = [...(slices || [])]
  const migList = [...(migrations || [])]
  const gaps = [...(blockingGaps || [])]
  const action = parseWhatIfChange(change, task)
  let taskS = action.task || task

  const baseMig = migList.length
  let baseBlock = 0
  for (const g of gaps) {
    const v = g?.gap ?? g?.duration ?? 0
    const n = Number(v)
    if (Number.isFinite(n)) baseBlock += n
  }
  const utilMap = coreUtilMap(coreUtils || [])
  const basePcts = Object.values(utilMap)
  const baseLb = loadBalanceScoreFromPcts(basePcts.length ? basePcts : [0])

  let taskNs = 0
  for (const sl of sliceList) {
    const d = Number(sl?.duration || 0)
    if (Number.isFinite(d)) taskNs += d
  }

  let simMig = baseMig
  let simBlock = baseBlock
  const simUtil = { ...utilMap }
  const notes = []
  let confidence
  const kind = action.kind

  if (kind === 'pin') {
    let core = action.core
    const cores = Object.keys(utilMap)
    if (core != null && cores.length && !(core in utilMap)) {
      return {
        ok: false,
        message: `No core ${core} in this trace (cores: ${cores.join(', ')})`,
        change,
        task: taskS,
      }
    }
    if (core == null) core = dominantCoreFromSlices(sliceList)
    if (core == null) core = quietestCore(coreUtils || [])
    action.core = core
    if (core != null) {
      simMig = 0
      const byCoreNs = {}
      for (const sl of sliceList) {
        const m = String(sl?.core || '').match(/(\d+)/)
        if (!m) continue
        const c = Number(m[1])
        const d = Number(sl?.duration || 0)
        byCoreNs[c] = (byCoreNs[c] || 0) + (Number.isFinite(d) ? d : 0)
      }
      if (taskNs > 0 && Object.keys(simUtil).length) {
        const totalUtil = Object.values(simUtil).reduce((a, b) => a + b, 0) || 1
        const taskUtilEst = Math.min(totalUtil, Math.max(1, totalUtil * 0.05))
        const cores = Object.keys(byCoreNs)
        if (cores.length) {
          for (const c of cores) {
            const share = taskUtilEst * (byCoreNs[c] / taskNs)
            const ci = Number(c)
            if (simUtil[ci] != null) simUtil[ci] = Math.max(0, simUtil[ci] - share)
          }
          simUtil[core] = (simUtil[core] || 0) + taskUtilEst
        } else {
          simUtil[core] = (simUtil[core] || 0) + taskUtilEst
        }
      }
      notes.push(`Pinned ${taskS || 'task'} → Core_${core}; migrations set to 0`)
      confidence = (sliceList.length || migList.length) ? 'Medium' : 'Low'
    } else {
      notes.push('Could not resolve target core; falling back to qualitative estimate')
      return estimateWhatIf({ change, task: taskS, findings })
    }
  } else if (kind === 'reduce_contention') {
    const factor = Number(action.factor || 0.5)
    simBlock = baseBlock * (1 - factor)
    notes.push(`Scaled blocking by ×${(1 - factor).toFixed(2)} (contention −${(factor * 100).toFixed(0)}%)`)
    confidence = gaps.length ? 'Medium' : 'Low'
  } else if (kind === 'priority') {
    if (action.direction === 'up') {
      simBlock = baseBlock * 0.75
      notes.push('Raised priority: estimated −25% blocking wait (risk: starve lower)')
    } else {
      simBlock = baseBlock * 1.15
      notes.push('Lowered priority: estimated +15% blocking wait')
    }
    confidence = 'Low'
  } else if (kind === 'reduce_migration') {
    const factor = Number(action.factor || 0.5)
    simMig = roundHalfEven(baseMig * (1 - factor))
    notes.push(`Migration count scaled by ×${(1 - factor).toFixed(2)}`)
    confidence = migList.length ? 'Medium' : 'Low'
  } else {
    const fallback = estimateWhatIf({ change, task: taskS, findings })
    fallback.simulator = 'none'
    fallback.disclaimer =
      'Heuristic estimate only — no slice replay '
      + '(phrase change as pin/affinity/priority/mutex to run simulator)'
    return fallback
  }

  const simLb = loadBalanceScoreFromPcts(Object.values(simUtil).length ? Object.values(simUtil) : basePcts)
  const deltas = {
    migrations: simMig - baseMig,
    blocking_ns: simBlock - baseBlock,
    load_balance_score: simLb - baseLb,
  }
  const costBase = 1 * baseMig + 0.000001 * baseBlock + 0.5 * Math.max(0, 100 - baseLb)
  const costSim = 1 * simMig + 0.000001 * simBlock + 0.5 * Math.max(0, 100 - simLb)
  return {
    ok: true,
    message: 'What-if heuristic simulation',
    disclaimer: 'Simulation / estimate — not measured RTOS behavior (heuristic slice-replay, not an RTOS kernel)',
    simulator: 'slice_replay_v1',
    change: String(change || '').trim(),
    task: taskS,
    action,
    baseline: {
      migrations: baseMig,
      blocking_ns: baseBlock,
      load_balance_score: Math.round(baseLb * 100) / 100,
      slices: sliceList.length,
    },
    simulated: {
      migrations: simMig,
      blocking_ns: simBlock,
      load_balance_score: Math.round(simLb * 100) / 100,
    },
    deltas: {
      migrations: deltas.migrations,
      blocking_ns: deltas.blocking_ns,
      load_balance_score: Math.round(deltas.load_balance_score * 100) / 100,
      cost: Math.round((costSim - costBase) * 1000) / 1000,
    },
    cost: {
      baseline: Math.round(costBase * 1000) / 1000,
      simulated: Math.round(costSim * 1000) / 1000,
    },
    notes,
    confidence,
    evidence_quality: confidence === 'Medium' ? 'Strong correlation' : 'Possible explanation',
    estimated_effect:
      `Δmig=${deltas.migrations >= 0 ? '+' : ''}${deltas.migrations}, `
      + `Δblock_ns=${deltas.blocking_ns >= 0 ? '+' : ''}${Math.round(deltas.blocking_ns)}, `
      + `ΔLB=${deltas.load_balance_score >= 0 ? '+' : ''}${deltas.load_balance_score.toFixed(1)}`,
    suggested_tools: [
      {
        name: 'optimize_experiment',
        arguments: taskS ? { task: taskS } : {},
        reason: 'Try ranked automatic experiments',
      },
      {
        name: 'correlate_events',
        arguments: taskS ? { task: taskS } : {},
        reason: 'Verify on timeline',
      },
    ],
  }
}

export function proposeOptimizationExperiments({
  task = '',
  slices = null,
  findings = null,
  coreUtils = null,
  limit = 5,
} = {}) {
  const lim = Math.max(1, Math.min(12, Math.trunc(Number(limit) || 5)))
  let taskS = String(task || '').trim()
  if (!taskS && findings) {
    const ranked = detectAnomalies(findings, { limit: 3 })
    for (const a of ranked.anomalies || []) {
      const t = a.task || guessTaskName(String(a.text || ''))
      if (t) {
        taskS = t
        break
      }
    }
  }
  const candidates = []
  const dom = dominantCoreFromSlices(slices || [])
  const quiet = quietestCore(coreUtils || [])
  if (taskS && dom != null) {
    candidates.push({
      change: `pin ${taskS} to Core_${dom}`,
      task: taskS,
      rationale: 'Pin to dominant execution core',
    })
  }
  if (taskS && quiet != null && quiet !== dom) {
    candidates.push({
      change: `pin ${taskS} to Core_${quiet}`,
      task: taskS,
      rationale: 'Pin to quietest core for load balance',
    })
  }
  if (taskS) {
    candidates.push({
      change: `reduce mutex contention 50% for ${taskS}`,
      task: taskS,
      rationale: 'Shorten critical sections / lock hold time',
    })
    candidates.push({
      change: `raise priority of ${taskS}`,
      task: taskS,
      rationale: 'Reduce blocking wait (risk: starvation)',
    })
    candidates.push({
      change: `reduce migrations 50% for ${taskS}`,
      task: taskS,
      rationale: 'Affinity / migration throttle',
    })
  }
  for (const a of (detectAnomalies(findings || [], { limit: 3 }).anomalies || [])) {
    const t = a.task || taskS
    const blob = `${a.title || ''} ${a.text || ''}`.toLowerCase()
    if (t && (/thrash|migrat/.test(blob)) && dom != null) {
      candidates.push({
        change: `pin ${t} to Core_${dom}`,
        task: t,
        rationale: `From finding ${a.id}`,
      })
    }
  }
  const seen = new Set()
  const out = []
  for (const c of candidates) {
    if (seen.has(c.change)) continue
    seen.add(c.change)
    out.push(c)
    if (out.length >= lim) break
  }
  return out
}

export function runOptimizationExperiments({
  task = '',
  slices = null,
  migrations = null,
  blockingGaps = null,
  coreUtils = null,
  findings = null,
  limit = 5,
} = {}) {
  const cands = proposeOptimizationExperiments({
    task, slices, findings, coreUtils, limit,
  })
  const results = []
  for (const c of cands) {
    const sim = simulateWhatIf({
      change: c.change,
      task: c.task || task,
      slices,
      migrations,
      blockingGaps,
      coreUtils,
      findings,
    })
    if (!sim.ok || sim.simulator === 'none') continue
    const costDelta = sim.deltas?.cost
    results.push({
      change: c.change,
      task: c.task || task,
      rationale: c.rationale,
      deltas: sim.deltas,
      baseline: sim.baseline,
      simulated: sim.simulated,
      cost_delta: costDelta,
      confidence: sim.confidence,
      notes: sim.notes,
    })
  }
  results.sort((a, b) => {
    const ac = a.cost_delta
    const bc = b.cost_delta
    if (ac == null && bc == null) return 0
    if (ac == null) return 1
    if (bc == null) return -1
    return ac - bc
  })
  results.forEach((r, i) => { r.rank = i + 1 })
  const best = results.length ? results[0] : null
  const suggested = []
  if (best) {
    suggested.push({
      name: 'what_if',
      arguments: { change: best.change || '', task: best.task || task },
      reason: 'Re-run best experiment detail',
    })
  }
  suggested.push({
    name: 'bookmark_finding',
    arguments: {},
    reason: 'Mark evidence on timeline',
  })
  return {
    ok: true,
    message: best
      ? `${results.length} experiment(s); best=${best.change}`
      : 'No runnable experiments (need task slices / metrics)',
    disclaimer: 'Simulation / estimate — not measured RTOS behavior (heuristic slice-replay, not an RTOS kernel)',
    experiments: results,
    best,
    suggested_tools: suggested,
  }
}

// --- Historical baseline learning (lightweight) ---------------------------

const BASELINE_METRIC_KEYS = ['wcet_us', 'blocking_us', 'migrations', 'response_us']

const BASELINE_PROFILE_VERSION = 2

function emptyBaselineProfile() {
  return { version: BASELINE_PROFILE_VERSION, samples: 0, tasks: {} }
}

/** Drop the durations of a profile stored by an older version: up to version 1
 *  those of a trace timed in µs were stored 1000 times too small, and a mean
 *  does not tell which traces it came from. */
export function upgradeBaselineProfile(profile) {
  if ((Number(profile.version) || 1) >= BASELINE_PROFILE_VERSION) return profile
  const tasks = {}
  for (const [task, metrics] of Object.entries(profile.tasks || {})) {
    if (!metrics || typeof metrics !== 'object') continue
    tasks[task] = { ...metrics }
    delete tasks[task].wcet_us
    delete tasks[task].blocking_us
  }
  return { ...profile, version: BASELINE_PROFILE_VERSION, tasks }
}

/** The one of `names` that is `task`, maybe spelled `[core/id]name`. */
function baselineTaskKey(task, names) {
  if (names.includes(task)) return task
  const want = taskMergeKey(task)
  return names.find(n => taskMergeKey(n) === want)
}

export function updateBaselineProfile(stored, snapshot) {
  let out
  if (stored && typeof stored === 'object') {
    const profile = upgradeBaselineProfile(stored)
    const tasksIn = (profile.tasks && typeof profile.tasks === 'object') ? profile.tasks : {}
    const tasksOut = {}
    for (const [t, m] of Object.entries(tasksIn)) {
      if (!m || typeof m !== 'object') continue
      const bucket = {}
      for (const [k, v] of Object.entries(m)) {
        if (v && typeof v === 'object') bucket[String(k)] = { ...v }
      }
      tasksOut[String(t)] = bucket
    }
    out = {
      version: Number(profile.version),
      samples: Number(profile.samples) || 0,
      tasks: tasksOut,
    }
  } else {
    out = emptyBaselineProfile()
  }
  const tasksIn = (snapshot && typeof snapshot === 'object') ? snapshot.tasks : null
  if (!tasksIn || typeof tasksIn !== 'object' || !Object.keys(tasksIn).length) {
    return out
  }
  for (const [taskRaw, metrics] of Object.entries(tasksIn)) {
    if (!metrics || typeof metrics !== 'object') continue
    const task = String(taskRaw).trim()
    if (!task) continue
    const name = baselineTaskKey(task, Object.keys(out.tasks)) ?? task
    if (!out.tasks[name]) out.tasks[name] = {}
    const bucket = out.tasks[name]
    for (const key of BASELINE_METRIC_KEYS) {
      const val = metrics[key]
      if (val == null) continue
      const x = Number(val)
      if (!Number.isFinite(x)) continue
      const stat = bucket[key] || { n: 0, mean: 0.0, m2: 0.0 }
      const n = Number(stat.n || 0) + 1
      let mean = Number(stat.mean || 0.0)
      let m2 = Number(stat.m2 || 0.0)
      const delta = x - mean
      mean += delta / n
      m2 += delta * (x - mean)
      bucket[key] = { n, mean, m2 }
    }
  }
  out.samples = Number(out.samples || 0) + 1
  return out
}

export function scoreAgainstBaseline(profile, snapshot, { zThreshold = 2.0 } = {}) {
  const z_threshold = Number(zThreshold) || 2.0
  const tasksProfile = (profile && typeof profile === 'object' && profile.tasks
    && typeof profile.tasks === 'object') ? profile.tasks : {}
  const tasksIn = (snapshot && typeof snapshot === 'object' && snapshot.tasks
    && typeof snapshot.tasks === 'object') ? snapshot.tasks : {}
  const scores = []
  const flagged = []
  for (const [taskRaw, metrics] of Object.entries(tasksIn)) {
    if (!metrics || typeof metrics !== 'object') continue
    const task = String(taskRaw).trim()
    const known = tasksProfile[baselineTaskKey(task, Object.keys(tasksProfile))]
    const baseBucket = known && typeof known === 'object' ? known : {}
    for (const key of BASELINE_METRIC_KEYS) {
      const val = metrics[key]
      if (val == null) continue
      const x = Number(val)
      if (!Number.isFinite(x)) continue
      const stat = baseBucket[key]
      const row = {
        task, metric: key, value: x,
        n: 0, mean: null, std: null, z: null, flag: false,
      }
      if (stat && typeof stat === 'object' && Number(stat.n || 0) >= 2) {
        const n = Number(stat.n)
        const mean = Number(stat.mean || 0.0)
        const variance = Number(stat.m2 || 0.0) / Math.max(1, n - 1)
        const std = Math.sqrt(variance)
        row.n = n
        row.mean = Math.round(mean * 10000) / 10000
        row.std = Math.round(std * 10000) / 10000
        if (std > 1e-9) {
          const z = (x - mean) / std
          row.z = Math.round(z * 1000) / 1000
          row.flag = Math.abs(z) > z_threshold
        } else if (Math.abs(x - mean) <= 1e-9 * Math.max(1, Math.abs(mean))) {
          row.z = 0.0
        } else {
          // All samples were equal: no z-score, but a change.
          row.flag = true
        }
      }
      scores.push(row)
      if (row.flag) flagged.push(row)
    }
  }
  // Changes from a constant baseline (no z) first.
  const rank = r => (r.z == null ? Infinity : Math.abs(r.z))
  flagged.sort((a, b) => (rank(b) - rank(a)) || 0)
  const constant = flagged.some(r => r.z == null)
  return {
    ok: true,
    message: `${scores.length} metric score(s); ${flagged.length} flagged `
      + `(|z|>${z_threshold}${constant ? ', or changed from a constant baseline' : ''})`,
    scores,
    flagged,
    z_threshold,
    has_baseline: Object.keys(tasksProfile).length > 0,
    suggested_tools: flagged.length
      ? [{ name: 'investigate', arguments: {}, reason: 'Drill into flagged task' }]
      : [],
  }
}

// --- AI-generated validation experiments ----------------------------------

export function recommendValidationExperiments(findings, {
  findingId = '', task = '', limit = 5,
} = {}) {
  const lim = Math.max(1, Math.min(20, Number(limit) || 5))
  const items = enrichFindingsWithIds(findings || [])
  let focus = null
  if (findingId) focus = resolveFinding(items, findingId)
  if (!focus && task) {
    const want = String(task).trim().toLowerCase()
    for (const f of items) {
      const t = String(f.task || guessTaskName(String(f.text || '')) || '')
      if (t && t.toLowerCase() === want) { focus = f; break }
    }
  }
  let pool
  if (focus) {
    pool = [focus]
  } else if (items.length) {
    const anomalies = detectAnomalies(items, { limit: Math.max(3, lim) })
    pool = (anomalies.anomalies || []).map(a => ({
      id: a.id, title: a.title, text: a.text, severity: a.severity, task: a.task,
    }))
  } else {
    pool = []
  }

  const experiments = []
  const seenTitles = new Set()
  const add = (title, kind, steps, rationale, fid) => {
    if (seenTitles.has(title)) return
    seenTitles.add(title)
    experiments.push({
      title,
      kind,
      steps: (steps || []).map(s => String(s)),
      rationale,
      evidence_finding: fid,
    })
  }

  for (const f of pool) {
    if (experiments.length >= lim) break
    const title = String(f.title || '')
    const text = String(f.text || '')
    const blob = `${title} ${text}`.toLowerCase()
    const t = String(f.task || guessTaskName(text) || task || '').trim()
    const fid = f.id
    const tname = t || 'the hot task'
    if (/thrash|migrat|bounc/.test(blob)) {
      add(
        `Simulate pinning ${tname} to its dominant core`,
        'simulation',
        [`what_if(change='pin ${tname} to Core_N')`, 'Compare migrations / load-balance deltas'],
        'Migration/thrash finding suggests core affinity fixes the bounce',
        fid,
      )
      add(
        `Pin ${tname} in firmware (vTaskCoreAffinitySet)`,
        'firmware',
        [`Call vTaskCoreAffinitySet(${tname}, mask) at startup / after creation`,
          'Re-run the same workload and re-capture a trace'],
        'Confirms the simulated affinity fix on real hardware',
        fid,
      )
      add(
        `Measure migration rate for ${tname} before/after the affinity fix`,
        'measurement',
        ['Capture baseline trace', 'Apply the affinity fix',
          'Capture candidate trace', 'Run compare_performance A vs B'],
        'Directly measures whether thrashing is resolved',
        fid,
      )
    } else if (/block|mutex|inversion|inherit/.test(blob)) {
      add(
        `Simulate reduced lock contention for ${tname}`,
        'simulation',
        [`what_if(change='reduce mutex contention 50% for ${tname}')`,
          'Compare blocking Max / response deltas'],
        'Blocking/mutex finding suggests shortening the critical section',
        fid,
      )
      add(
        `Shorten the critical section for ${tname} (firmware)`,
        'firmware',
        ['Reduce work performed while the mutex is held',
          'Or switch to a priority-inheritance mutex (xSemaphoreCreateMutex, not a binary semaphore)'],
        'Addresses priority inversion / long hold times at the source',
        fid,
      )
      add(
        `Measure blocking Max for ${tname} before/after the fix`,
        'measurement',
        ['Capture baseline trace', 'Apply the fix', 'Capture candidate trace',
          `query_raw_metric(task=${tname}, metric=blocking) on both`],
        'Confirms blocking wait actually dropped',
        fid,
      )
    } else if (/wcet|spike|execution|cpu/.test(blob)) {
      add(
        `Profile execution slices for ${tname}`,
        'measurement',
        [`query_raw_metric(task=${tname}, metric=execution)`,
          'Jump to the Max slice and inspect surrounding events'],
        'WCET/CPU spike finding needs a profiling pass before code changes',
        fid,
      )
      add(
        `Trim or split the long slice on ${tname} (firmware)`,
        'firmware',
        ['Break the long critical section / loop into smaller chunks',
          'Re-measure Max execution after the change'],
        'Directly reduces WCET at the source',
        fid,
      )
    } else if (/load|balance/.test(blob)) {
      add(
        'Simulate rebalanced task placement',
        'simulation',
        ['optimize_experiment() to rank candidate placements',
          'Compare Load Balance Score deltas'],
        'Load-balance finding suggests a placement change',
        fid,
      )
      add(
        'Measure Load Balance Score before/after static affinity',
        'measurement',
        ['Capture baseline trace', 'Apply static core assignment',
          'Capture candidate trace', 'Run analyze_traces or compare_performance'],
        'Confirms the placement change improves balance',
        fid,
      )
    } else if (/deadline|budget/.test(blob)) {
      add(
        `Re-check budget compliance for ${tname} after a fix`,
        'measurement',
        ['check_budget() with the configured WCET/response/deadline budgets'],
        'Deadline/budget finding needs a direct budget re-check',
        fid,
      )
    } else {
      add(
        `Investigate ${title || 'this finding'} further`,
        'measurement',
        ['investigate(finding_id) for a root-cause chain', 'correlate_events for supporting evidence'],
        'No specialised heuristic match — needs more evidence first',
        fid,
      )
    }
  }
  const finalExperiments = experiments.slice(0, lim)
  return {
    ok: true,
    message: `${finalExperiments.length} validation experiment(s) suggested`,
    experiments: finalExperiments,
    disclaimer: 'Simulation / estimate — not measured RTOS behavior; firmware steps '
      + 'are suggestions to implement and re-trace, not applied automatically',
  }
}
