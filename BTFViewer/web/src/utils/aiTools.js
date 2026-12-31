import { matchingTagChannels, tagChannelLabel, tagStatsRows } from './tagAnalysis.js'
/**
 * Viewer tool-calling schema for the AI Assistant.
 * Keep in sync with btf_viewer_pkg/ai_tools.py.
 */
import { taskDisplayName, taskMergeKey, taskReprGet } from './colors.js'
import { csvGuard } from './csvGuard.js'
import { resolveStatsSectionId, statsSectionTitle } from './statsPins.js'
import { migrationsInRange } from './migrationAnalysis.js'
import { iterPreemptionEvents } from './statsAnalysis.js'
import { activationLatencyRows, readyGapRows } from './timingLatency.js'
import { switchReasonRows } from './schedulingLoad.js'
import { formatInterruptLatencyRejected, interruptLatencyRejectedCount, interruptLatencyRows, interruptLatencySummary } from './irqLatency.js'
import { harvestUxEvents } from './uxExplore.js'
import { computeFindHits } from './findAnalysis.js'
import { NS_PER_UNIT, traceUnitsToNs } from './timeFormat.js'
import {
  btfHtmlReportDocument,
  HTML_REPORT_TOC_CSS,
  HTML_REPORT_TOC_SCRIPT,
  htmlApplyCollapsibleToc,
} from './htmlReport.js'
import {
  analyzeMultiTraces,
  buildCorrelationTimeline,
  buildCriticalPath,
  buildInvestigationPackage,
  buildInvestigationReplay,
  buildInvestigateContext,
  buildOptimizationAdvice,
  checkTaskBudgets,
  comparePerformanceMetrics,
  compareTasksMetrics,
  detectAnomalies,
  detectPriorityInversion,
  estimateWhatIf,
  evidenceDuration,
  explainRegression,
  findRelatedFindings,
  formatBookmarkLabel,
  conclusionStatusFromPayload,
  generateStructuredReport,
  maxToolRoundsForTemplate,
  recommendValidationExperiments,
  resolveFinding,
  runOptimizationExperiments,
  scoreAgainstBaseline,
  simulateWhatIf,
  snapshotFromSummary,
} from './aiInvestigation.js'
import {
  AI_TOOL_MODEL_HIDDEN,
  enrichHypotheses,
  explainFindingPayload,
  filterToolsForContextMode,
  hasHypothesis,
  interpretInvestigationQuery,
  setHypothesisStatus,
  validateExperiment,
} from './aiCase.js'
import {
  assessEvidenceSufficiency,
  buildCausalChain,
  clusterFindings,
  detectContradictions,
  findSimilarInvestigations,
  generateExperimentPlan,
  generateFingerprint,
  planInvestigation,
  recordExperimentOutcome,
  regressionLocalize,
  scoreInvestigationTool,
  loadExperimentOutcomes,
  experimentOutcomes,
  suggestScope,
} from './aiPlanner.js'
import {
  analyzeDistribution,
  analyzePeriodicity,
  analyzeTemporalCausality,
  buildTaskDependencyGraph,
  challengeConclusion,
  closeInvestigation,
  clusterIncidents,
  decomposeResponseTime,
  investigationMemory,
  rankRootCauses,
  setInvestigationMemory,
  investigationMemoryStore,
  summarizeInvestigationContext,
  verifyClaim,
} from './aiCausal.js'
import { coreUtilPctRows } from './traceCompare.js'

export const AI_TOOL_SET_CURSORS = 'set_cursors'
export const AI_TOOL_ZOOM_TO_RANGE = 'zoom_to_range'
export const AI_TOOL_HIGHLIGHT_TASK = 'highlight_task'
export const AI_TOOL_SET_VIEW_MODE = 'set_view_mode'
export const AI_TOOL_OPEN_CORRIDOR = 'open_corridor_inspector'
export const AI_TOOL_OPEN_STATS_SECTION = 'open_statistics_section'
export const AI_TOOL_ADD_ANNOTATION = 'add_annotation'
export const AI_TOOL_QUERY_RAW_METRIC = 'query_raw_metric'
export const AI_TOOL_EXPORT_REPORT = 'export_report'
export const AI_TOOL_CLEAR_MARKS = 'clear_marks'
export const AI_TOOL_RESET_VIEW = 'reset_view'
export const AI_TOOL_SEARCH_TIMELINE = 'search_timeline'
export const AI_TOOL_TRIGGER_COMPARE = 'trigger_compare'
export const AI_TOOL_INVESTIGATE = 'investigate'
export const AI_TOOL_DETECT_ANOMALIES = 'detect_anomalies'
export const AI_TOOL_CORRELATE_EVENTS = 'correlate_events'
export const AI_TOOL_FIND_CRITICAL_PATH = 'find_critical_path'
export const AI_TOOL_COMPARE_PERFORMANCE = 'compare_performance'
export const AI_TOOL_GENERATE_REPORT = 'generate_report'
export const AI_TOOL_CHECK_BUDGET = 'check_budget'
export const AI_TOOL_OPTIMIZE = 'optimize'
export const AI_TOOL_REGRESSION_EXPLAIN = 'regression_explain'
export const AI_TOOL_BOOKMARK_FINDING = 'bookmark_finding'
export const AI_TOOL_INVESTIGATION_REPLAY = 'investigation_replay'
export const AI_TOOL_WHAT_IF = 'what_if'
export const AI_TOOL_OPTIMIZE_EXPERIMENT = 'optimize_experiment'
export const AI_TOOL_ANALYZE_TRACES = 'analyze_traces'
export const AI_TOOL_BASELINE_SCORE = 'baseline_score'
export const AI_TOOL_RECOMMEND_EXPERIMENTS = 'recommend_experiments'
export const AI_TOOL_EXPORT_INVESTIGATION = 'export_investigation'
export const AI_TOOL_DETECT_PRIORITY_INVERSION = 'detect_priority_inversion'
export const AI_TOOL_FIND_RELATED_FINDINGS = 'find_related_findings'
export const AI_TOOL_COMPARE_TASKS = 'compare_tasks'
export const AI_TOOL_EXPLAIN_FINDING = 'explain_finding'
export const AI_TOOL_INTERPRET_QUERY = 'interpret_query'
export const AI_TOOL_VALIDATE_EXPERIMENT = 'validate_experiment'
export const AI_TOOL_MANAGE_HYPOTHESES = 'manage_hypotheses'
export const AI_TOOL_PLAN_INVESTIGATION = 'plan_investigation'
export const AI_TOOL_SUGGEST_SCOPE = 'suggest_scope'
export const AI_TOOL_DETECT_CONTRADICTIONS = 'detect_contradictions'
export const AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY = 'assess_evidence_sufficiency'
export const AI_TOOL_CLUSTER_FINDINGS = 'cluster_findings'
export const AI_TOOL_GENERATE_FINGERPRINT = 'generate_fingerprint'
export const AI_TOOL_FIND_SIMILAR_INVESTIGATIONS = 'find_similar_investigations'
export const AI_TOOL_REGRESSION_LOCALIZE = 'regression_localize'
export const AI_TOOL_BUILD_CAUSAL_CHAIN = 'build_causal_chain'
export const AI_TOOL_GENERATE_EXPERIMENT_PLAN = 'generate_experiment_plan'
export const AI_TOOL_RECORD_EXPERIMENT_OUTCOME = 'record_experiment_outcome'
export const AI_TOOL_SCORE_INVESTIGATION = 'score_investigation'
export const AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY = 'analyze_temporal_causality'
export const AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH = 'build_task_dependency_graph'
export const AI_TOOL_DECOMPOSE_RESPONSE_TIME = 'decompose_response_time'
export const AI_TOOL_RANK_ROOT_CAUSES = 'rank_root_causes'
export const AI_TOOL_VERIFY_CLAIM = 'verify_claim'
export const AI_TOOL_CHALLENGE_CONCLUSION = 'challenge_conclusion'
export const AI_TOOL_INVESTIGATION_MEMORY = 'investigation_memory'
export const AI_TOOL_CLUSTER_INCIDENTS = 'cluster_incidents'
export const AI_TOOL_CLOSE_INVESTIGATION = 'close_investigation'
export const AI_TOOL_ANALYZE_DISTRIBUTION = 'analyze_distribution'
export const AI_TOOL_ANALYZE_PERIODICITY = 'analyze_periodicity'
export const AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT = 'summarize_investigation_context'

export const AI_TOOL_CAPABILITY_VIEWER_MUTATION = 'viewer_mutation'
export const AI_TOOL_CAPABILITY_EXPORT = 'export'
export const AI_TOOL_CAPABILITY_STORAGE = 'storage'
export const AI_TOOL_CAPABILITY_HEURISTIC = 'heuristic'
export const AI_TOOL_CAPABILITY_READ_ONLY = 'read_only'

const AI_TOOL_CAPABILITY_BY_NAME = {
  [AI_TOOL_SET_CURSORS]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_ZOOM_TO_RANGE]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_HIGHLIGHT_TASK]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_SET_VIEW_MODE]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_OPEN_CORRIDOR]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_OPEN_STATS_SECTION]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_ADD_ANNOTATION]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_CLEAR_MARKS]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_RESET_VIEW]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_TRIGGER_COMPARE]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_BOOKMARK_FINDING]: AI_TOOL_CAPABILITY_VIEWER_MUTATION,
  [AI_TOOL_EXPORT_REPORT]: AI_TOOL_CAPABILITY_EXPORT,
  [AI_TOOL_EXPORT_INVESTIGATION]: AI_TOOL_CAPABILITY_EXPORT,
  [AI_TOOL_MANAGE_HYPOTHESES]: AI_TOOL_CAPABILITY_STORAGE,
  [AI_TOOL_INVESTIGATION_MEMORY]: AI_TOOL_CAPABILITY_STORAGE,
  [AI_TOOL_RECORD_EXPERIMENT_OUTCOME]: AI_TOOL_CAPABILITY_STORAGE,
  [AI_TOOL_CLOSE_INVESTIGATION]: AI_TOOL_CAPABILITY_STORAGE,
  [AI_TOOL_WHAT_IF]: AI_TOOL_CAPABILITY_HEURISTIC,
  [AI_TOOL_OPTIMIZE_EXPERIMENT]: AI_TOOL_CAPABILITY_HEURISTIC,
  [AI_TOOL_OPTIMIZE]: AI_TOOL_CAPABILITY_HEURISTIC,
  [AI_TOOL_RECOMMEND_EXPERIMENTS]: AI_TOOL_CAPABILITY_HEURISTIC,
  [AI_TOOL_GENERATE_EXPERIMENT_PLAN]: AI_TOOL_CAPABILITY_HEURISTIC,
  [AI_TOOL_BASELINE_SCORE]: AI_TOOL_CAPABILITY_HEURISTIC,
}

export function aiToolCapability(name) {
  const key = String(name || '').trim()
  return AI_TOOL_CAPABILITY_BY_NAME[key] || AI_TOOL_CAPABILITY_READ_ONLY
}

export function annotateToolCapabilities(tools = []) {
  return (tools || []).map((tool) => {
    if (!tool || typeof tool !== 'object') return tool
    const fn = tool.function && typeof tool.function === 'object' ? { ...tool.function } : null
    if (!fn) return { ...tool }
    const name = String(fn.name || '').trim()
    const cap = aiToolCapability(name)
    const desc = String(fn.description || '').replace(/\s+$/, '')
    const tag = `[capability: ${cap}]`
    if (!desc.includes(tag)) {
      fn.description = desc ? `${desc} ${tag}` : tag
    }
    return { ...tool, function: fn }
  })
}

export const AI_VIEWER_TOOL_NAMES = [
  AI_TOOL_SET_CURSORS,
  AI_TOOL_ZOOM_TO_RANGE,
  AI_TOOL_HIGHLIGHT_TASK,
  AI_TOOL_SET_VIEW_MODE,
  AI_TOOL_OPEN_CORRIDOR,
  AI_TOOL_OPEN_STATS_SECTION,
  AI_TOOL_ADD_ANNOTATION,
  AI_TOOL_QUERY_RAW_METRIC,
  AI_TOOL_EXPORT_REPORT,
  AI_TOOL_CLEAR_MARKS,
  AI_TOOL_RESET_VIEW,
  AI_TOOL_SEARCH_TIMELINE,
  AI_TOOL_TRIGGER_COMPARE,
  AI_TOOL_INVESTIGATE,
  AI_TOOL_DETECT_ANOMALIES,
  AI_TOOL_CORRELATE_EVENTS,
  AI_TOOL_FIND_CRITICAL_PATH,
  AI_TOOL_COMPARE_PERFORMANCE,
  AI_TOOL_GENERATE_REPORT,
  AI_TOOL_CHECK_BUDGET,
  AI_TOOL_OPTIMIZE,
  AI_TOOL_REGRESSION_EXPLAIN,
  AI_TOOL_BOOKMARK_FINDING,
  AI_TOOL_WHAT_IF,
  AI_TOOL_OPTIMIZE_EXPERIMENT,
  AI_TOOL_ANALYZE_TRACES,
  AI_TOOL_BASELINE_SCORE,
  AI_TOOL_RECOMMEND_EXPERIMENTS,
  AI_TOOL_EXPORT_INVESTIGATION,
  AI_TOOL_DETECT_PRIORITY_INVERSION,
  AI_TOOL_FIND_RELATED_FINDINGS,
  AI_TOOL_COMPARE_TASKS,
  AI_TOOL_EXPLAIN_FINDING,
  AI_TOOL_INTERPRET_QUERY,
  AI_TOOL_VALIDATE_EXPERIMENT,
  AI_TOOL_MANAGE_HYPOTHESES,
  AI_TOOL_PLAN_INVESTIGATION,
  AI_TOOL_SUGGEST_SCOPE,
  AI_TOOL_DETECT_CONTRADICTIONS,
  AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY,
  AI_TOOL_CLUSTER_FINDINGS,
  AI_TOOL_GENERATE_FINGERPRINT,
  AI_TOOL_FIND_SIMILAR_INVESTIGATIONS,
  AI_TOOL_REGRESSION_LOCALIZE,
  AI_TOOL_BUILD_CAUSAL_CHAIN,
  AI_TOOL_GENERATE_EXPERIMENT_PLAN,
  AI_TOOL_RECORD_EXPERIMENT_OUTCOME,
  AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY,
  AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH,
  AI_TOOL_DECOMPOSE_RESPONSE_TIME,
  AI_TOOL_RANK_ROOT_CAUSES,
  AI_TOOL_VERIFY_CLAIM,
  AI_TOOL_CHALLENGE_CONCLUSION,
  AI_TOOL_INVESTIGATION_MEMORY,
  AI_TOOL_CLUSTER_INCIDENTS,
  AI_TOOL_CLOSE_INVESTIGATION,
  AI_TOOL_ANALYZE_DISTRIBUTION,
  AI_TOOL_ANALYZE_PERIODICITY,
  AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT,
]

// Namespace / prose junk models sometimes glue onto a tool name. `nextstep:` is
// the big one: the model confuses the `nextstep:{action}` prose follow-up
// convention with an actual tool call (e.g. `nextstep:open_statistics`).
// Keep in sync with btf_viewer_pkg/ai_tools.py.
const TOOL_NAME_PREFIX_JUNK = [
  'nextstep:', 'next_step:', 'next-step:', 'nextstep_', 'nextstep.',
  'functions.', 'default_api.', 'default_api:', 'tool:', 'tool.', 'btftool:',
  'btf:', 'viewer:', 'function:', 'api.',
]
const NEXTSTEP_PREFIXES = ['nextstep:', 'next_step:', 'next-step:', 'nextstep_']
// Common near-miss names, incl. ones safe to accept even from a `nextstep:` line.
const TOOL_NAME_ALIASES = {
  open_statistics: AI_TOOL_OPEN_STATS_SECTION,
  open_stats: AI_TOOL_OPEN_STATS_SECTION,
  open_stats_section: AI_TOOL_OPEN_STATS_SECTION,
  open_statistics_section: AI_TOOL_OPEN_STATS_SECTION,
  statistics_section: AI_TOOL_OPEN_STATS_SECTION,
  stats_section: AI_TOOL_OPEN_STATS_SECTION,
  goto_statistics: AI_TOOL_OPEN_STATS_SECTION,
  show_statistics: AI_TOOL_OPEN_STATS_SECTION,
  open_statistics_page: AI_TOOL_OPEN_STATS_SECTION,
  set_cursor: AI_TOOL_SET_CURSORS,
  place_cursors: AI_TOOL_SET_CURSORS,
  place_cursor: AI_TOOL_SET_CURSORS,
  add_cursors: AI_TOOL_SET_CURSORS,
  zoom_range: AI_TOOL_ZOOM_TO_RANGE,
  zoom_to: AI_TOOL_ZOOM_TO_RANGE,
  view_mode: AI_TOOL_SET_VIEW_MODE,
  annotate: AI_TOOL_ADD_ANNOTATION,
  search: AI_TOOL_SEARCH_TIMELINE,
}

/** True if `name` is a `nextstep:{action}` suggestion mis-sent as a tool. */
export function looksLikeNextstepPseudoTool(name) {
  const n = String(name ?? '').trim().toLowerCase().replace(/ /g, '')
  return NEXTSTEP_PREFIXES.some((p) => n.startsWith(p))
}

/**
 * Best-effort map a model-emitted tool name onto a real one: strip namespace /
 * `nextstep:` junk and normalise separators, then match exactly or via a small
 * alias table. An ordinary namespaced name also accepts a unique prefix
 * (`open_statistics` -> `open_statistics_section`); a `nextstep:{action}`
 * pseudo-call is resolved only by exact / alias match (prose by convention), so
 * an unrelated one stays unresolved and is dropped rather than mis-routed.
 * Keep in sync with btf_viewer_pkg/ai_tools.py `canonical_tool_name`.
 */
export function canonicalToolName(name) {
  let n = String(name ?? '').trim()
  if (!n) return ''
  let low = n.toLowerCase()
  let fromNextstep = false
  for (const pre of TOOL_NAME_PREFIX_JUNK) {
    if (low.startsWith(pre)) {
      fromNextstep = NEXTSTEP_PREFIXES.includes(pre)
      n = n.slice(pre.length).trim().replace(/^[-:._/\s]+/, '').trim()
      break
    }
  }
  n = n.replace(/[\s-]+/g, '_').replace(/^_+|_+$/g, '')  // tool names are snake_case
  low = n.toLowerCase()
  if (AI_VIEWER_TOOL_NAMES.includes(n)) return n
  if (AI_VIEWER_TOOL_NAMES.includes(low)) return low
  if (Object.prototype.hasOwnProperty.call(TOOL_NAME_ALIASES, low)) return TOOL_NAME_ALIASES[low]
  if (low && !fromNextstep) {
    const matches = [...new Set(AI_VIEWER_TOOL_NAMES.filter(
      (t) => t === low || t.startsWith(low) || low.startsWith(t)))]
    if (matches.length === 1) return matches[0]
  }
  return n
}

export const AI_BOOKMARK_KINDS = [
  'root_cause', 'evidence', 'correlated', 'reference',
]

export const AI_FIND_MODES = [
  'contains', 'exact', 'regex', 'sti', 'tags', 'intervals',
  'lifecycle', 'pointers', 'migrations',
]
export const AI_CLEAR_MARKS_TARGETS = [
  'annotations', 'cursors', 'bookmarks', 'all', 'everything',
]

export const AI_RAW_METRIC_PRIORITY = 'priority_inheritance'
export const AI_RAW_METRIC_EXECUTION = 'execution'
export const AI_RAW_METRIC_MIGRATIONS = 'migrations'
export const AI_RAW_METRIC_BLOCKING = 'blocking'
export const AI_RAW_METRIC_SYNC = 'sync'
export const AI_RAW_METRIC_FINDINGS = 'findings'
export const AI_RAW_METRIC_ACTIVATION = 'activation'
export const AI_RAW_METRIC_READY_GAP = 'ready_gap'
export const AI_RAW_METRIC_SWITCH_REASON = 'switch_reason'
export const AI_RAW_METRIC_IRQ_LATENCY = 'interrupt_latency'
export const AI_RAW_METRIC_NAMES = [
  AI_RAW_METRIC_PRIORITY,
  AI_RAW_METRIC_EXECUTION,
  AI_RAW_METRIC_MIGRATIONS,
  AI_RAW_METRIC_BLOCKING,
  AI_RAW_METRIC_SYNC,
  AI_RAW_METRIC_FINDINGS,
  AI_RAW_METRIC_ACTIVATION,
  AI_RAW_METRIC_READY_GAP,
  AI_RAW_METRIC_SWITCH_REASON,
  AI_RAW_METRIC_IRQ_LATENCY,
]
const RAW_METRIC_ALIASES = {
  priority_inheritance: AI_RAW_METRIC_PRIORITY,
  priority: AI_RAW_METRIC_PRIORITY,
  pi: AI_RAW_METRIC_PRIORITY,
  inversion: AI_RAW_METRIC_PRIORITY,
  inherit: AI_RAW_METRIC_PRIORITY,
  execution: AI_RAW_METRIC_EXECUTION,
  wcet: AI_RAW_METRIC_EXECUTION,
  cpu: AI_RAW_METRIC_EXECUTION,
  slices: AI_RAW_METRIC_EXECUTION,
  run: AI_RAW_METRIC_EXECUTION,
  migrations: AI_RAW_METRIC_MIGRATIONS,
  migration: AI_RAW_METRIC_MIGRATIONS,
  migr: AI_RAW_METRIC_MIGRATIONS,
  thrash: AI_RAW_METRIC_MIGRATIONS,
  blocking: AI_RAW_METRIC_BLOCKING,
  block: AI_RAW_METRIC_BLOCKING,
  wait: AI_RAW_METRIC_BLOCKING,
  sync: AI_RAW_METRIC_SYNC,
  mutex: AI_RAW_METRIC_SYNC,
  semaphore: AI_RAW_METRIC_SYNC,
  lock: AI_RAW_METRIC_SYNC,
  findings: AI_RAW_METRIC_FINDINGS,
  finding: AI_RAW_METRIC_FINDINGS,
  analysis: AI_RAW_METRIC_FINDINGS,
  activation: AI_RAW_METRIC_ACTIVATION,
  activation_latency: AI_RAW_METRIC_ACTIVATION,
  release: AI_RAW_METRIC_ACTIVATION,
  release_jitter: AI_RAW_METRIC_ACTIVATION,
  ready_gap: AI_RAW_METRIC_READY_GAP,
  'ready-gap': AI_RAW_METRIC_READY_GAP,
  readygap: AI_RAW_METRIC_READY_GAP,
  starvation: AI_RAW_METRIC_READY_GAP,
  starved: AI_RAW_METRIC_READY_GAP,
  switch_reason: AI_RAW_METRIC_SWITCH_REASON,
  'switch-reason': AI_RAW_METRIC_SWITCH_REASON,
  switchreason: AI_RAW_METRIC_SWITCH_REASON,
  preempted: AI_RAW_METRIC_SWITCH_REASON,
  voluntary: AI_RAW_METRIC_SWITCH_REASON,
  interrupt_latency: AI_RAW_METRIC_IRQ_LATENCY,
  irq_latency: AI_RAW_METRIC_IRQ_LATENCY,
  irq: AI_RAW_METRIC_IRQ_LATENCY,
  interrupt: AI_RAW_METRIC_IRQ_LATENCY,
  isr_latency: AI_RAW_METRIC_IRQ_LATENCY,
  timer_latency: AI_RAW_METRIC_IRQ_LATENCY,
}
const MAX_RAW_METRIC_ROWS = 40
export const MAX_SEARCH_HITS = 40
const MAX_ANNOTATION_NOTE = 240

/** QTextBrowser truncates scheme:digits; use a path. */
const BTF_JUMP_HREF_RE = /btfjump:(?:\/\/)?(?:time\/)?([0-9]+(?:\.[0-9]+)?)/i
const BTF_RANGE_HREF_RE = /btfrange:(?:\/\/)?(?:lo\/)?([0-9]+(?:\.[0-9]+)?)\/([0-9]+(?:\.[0-9]+)?)/i
const BTF_HIGHLIGHT_HREF_RE = /btfhighlight:(?:\/\/)?(?:task\/)?(.+)$/i

export function btfJumpHref(value) {
  const n = Number(value)
  if (!Number.isFinite(n)) return 'btfjump:time/0'
  const token = Number.isInteger(n) || n === Math.trunc(n) ? String(Math.trunc(n)) : String(n)
  return `btfjump:time/${token}`
}

export function parseBtfJumpHref(href, dataJump) {
  if (dataJump != null && dataJump !== '' && Number.isFinite(Number(dataJump))) {
    return Number(dataJump)
  }
  const m = BTF_JUMP_HREF_RE.exec(String(href || ''))
  return m ? Number(m[1]) : NaN
}

export function btfRangeHref(lo, hi) {
  const tok = (value) => {
    const n = Number(value)
    if (!Number.isFinite(n)) return '0'
    return Number.isInteger(n) || n === Math.trunc(n) ? String(Math.trunc(n)) : String(n)
  }
  return `btfrange:${tok(lo)}/${tok(hi)}`
}

export function parseBtfRangeHref(href) {
  const m = BTF_RANGE_HREF_RE.exec(String(href || ''))
  if (!m) return null
  const lo = Number(m[1])
  const hi = Number(m[2])
  if (!Number.isFinite(lo) || !Number.isFinite(hi)) return null
  return { lo, hi }
}

export function btfHighlightHref(name) {
  return `btfhighlight:task/${encodeURIComponent(String(name || '').trim())}`
}

export function parseBtfHighlightHref(href, dataHighlight) {
  // Unlike the href, the attribute holds the plain name.
  if (dataHighlight) return String(dataHighlight)
  const m = BTF_HIGHLIGHT_HREF_RE.exec(String(href || '').trim())
  if (!m) return ''
  try {
    return decodeURIComponent(m[1].replace(/^\/+/, ''))
  } catch {
    return m[1]
  }
}

const BTF_STATS_HREF_RE = /^btfstats:(?:section\/)?([A-Za-z0-9_-]+)$/i

export function btfStatsHref(sectionId) {
  const sid = String(sectionId || '').trim()
  return sid ? `btfstats:section/${sid}` : 'btfstats:section/'
}

export function parseBtfStatsHref(href) {
  const raw = String(href || '').trim()
  const m = BTF_STATS_HREF_RE.exec(raw)
  if (m) return String(m[1] || '').trim()
  const low = raw.toLowerCase()
  if (low.startsWith('btfstats:')) {
    return raw.split(':', 2)[1].replace(/^\/+/, '').replace(/^section\//i, '').trim()
  }
  return ''
}

// Tool-use policy (also AI_TOOL_PROMPT). Keep in sync with btf_viewer_pkg/ai_tools.py.
export const AI_TOOL_PROMPT = 'Use native tools only when evidence or an explicit viewer action requires them.\n\n1. Establish scope, subject, and comparison direction.\n2. Use the minimum sufficient evidence tool.\n3. Check missing links, contradictions, and credible alternatives.\n4. Continue only if another result could change the verdict.\n5. Verify before asserting a high-confidence root cause.\n\n- Use planning tools only for broad or ambiguous investigations.\n- Use exact metric or timeline tools when summaries lack required evidence.\n- For comparisons, A is Baseline A, B is Candidate B, table delta = A - B, and verdicts describe Candidate B versus Baseline A.\n- Use simulation or optimization only when requested.\n- Generate a report when requested. For Report mode or an explicit save/download,\n  call export_report after generate_report; otherwise export only when asked.\n- Analysis alone does not authorize viewer changes. Apply viewer changes only\n  when explicitly requested or promised by the selected workflow.\n- Stop when evidence is sufficient or tools cannot resolve the uncertainty.\n- Empty tool results mean no matching data in scope; say so and do not invent\n  values. Failed tools are failures \u2014 never claim the action or export succeeded.\n- Never claim an unconfirmed result, viewer change, or export.\n- After tools, separate retrieved evidence from applied viewer changes.\n- Use Mermaid only when it clarifies a supported relationship and the mode\n  permits it.'
export const AI_TOOL_SYSTEM_ADDENDUM = AI_TOOL_PROMPT
export const AI_MERMAID_SEQUENCE_EXAMPLE = `\`\`\`mermaid
sequenceDiagram
  autonumber
  participant L as Low[266] (Core 0)
  participant M as Med[267] (Core 0)
  participant H as High[268] (Core 0)
  L->>Mutex(0x80018700): take
  M->>Core 0: runs work
  H->>Mutex(0x80018700): take (Blocked)
  Note over L: Kernel boosts Low -> Pri 4
  L->>Mutex(0x80018700): give
  H->>Mutex(0x80018700): acquires lock
\`\`\``

export const AI_MERMAID_MIGRATION_EXAMPLE = `\`\`\`mermaid
graph LR
  C0[Core_0] -->|12| C1[Core_1]
  C1 -->|3| C0
\`\`\``

const MAX_CURSORS_TOOL = 8
export const MAX_TOOL_ROUNDS = 4

export function aiViewerToolsForMode(mode = null, stage = '') {
  return filterToolsForContextMode(aiViewerTools(), mode, stage)
}

export function aiViewerTools() {
  const hidden = new Set(AI_TOOL_MODEL_HIDDEN)
  return annotateToolCapabilities([
    {
      type: 'function',
      function: {
        name: AI_TOOL_SET_CURSORS,
        description:
          'Clear existing cursors and place new ones at the given '
          + 'trace timestamps. Enables Limit to C1–Cn statistics when '
          + 'two or more cursors are placed.',
        parameters: {
          type: 'object',
          properties: {
            timestamps: {
              type: 'array',
              items: { type: 'number' },
              description:
                'trace_time_unit timestamps (same unit as jump:TIME), '
                + 'earliest to latest. 1–8 values.',
            },
          },
          required: ['timestamps'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ZOOM_TO_RANGE,
        description: 'Zoom and pan the timeline so start_time..end_time fills the view.',
        parameters: {
          type: 'object',
          properties: {
            start_time: {
              type: 'number',
              description: 'Range start in trace_time_unit (same as jump:TIME).',
            },
            end_time: {
              type: 'number',
              description: 'Range end in trace_time_unit (same as jump:TIME).',
            },
          },
          required: ['start_time', 'end_time'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_HIGHLIGHT_TASK,
        description:
          'Lock-highlight a task on the timeline (Task View). '
          + 'Pass empty string to clear the highlight.',
        parameters: {
          type: 'object',
          properties: {
            task_name_or_id: {
              type: 'string',
              description:
                'Task display name (e.g. Low[266]), merge key, or numeric task id.',
            },
          },
          required: ['task_name_or_id'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_SET_VIEW_MODE,
        description: 'Switch Task View vs Core View and optional timeline orientation.',
        parameters: {
          type: 'object',
          properties: {
            mode: {
              type: 'string',
              enum: ['task', 'core'],
              description: 'task = one row per task; core = one row per core.',
            },
            orientation: {
              type: 'string',
              enum: ['horizontal', 'vertical'],
              description: 'Optional layout orientation.',
            },
          },
          required: ['mode'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_OPEN_CORRIDOR,
        description:
          'Open the Migration & Corridor Inspector. Optionally focus a '
          + 'directed core pair (e.g. Core_0 → Core_1).',
        parameters: {
          type: 'object',
          properties: {
            core_from: {
              type: 'string',
              description: 'Source core name (e.g. Core_0).',
            },
            core_to: {
              type: 'string',
              description: 'Destination core name (e.g. Core_1).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_OPEN_STATS_SECTION,
        description:
          'Open the Statistics panel and scroll to one section so the '
          + 'engineer sees the numbers behind a claim. Does not change '
          + 'scope or cursors. Common ids: health, cores, exec, block, '
          + 'inter, response, dispatch, irq_latency, priority, sync, queue, '
          + 'preemption, migrations, switch_reason, sched_load, '
          + 'activation, ready_gap, idle, sync_level, wcet, tags, '
          + 'intervals, deadline, tasks; a page title also works.',
        parameters: {
          type: 'object',
          properties: {
            section: {
              type: 'string',
              description:
                'Statistics section id (e.g. "sync") or page '
                + 'title (e.g. "Mutex Blocking").',
            },
          },
          required: ['section'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ADD_ANNOTATION,
        description:
          'Place an orange timeline annotation at a timestamp '
          + '(same unit as jump:TIME) and jump there. Use this to mark '
          + 'anomalous spikes, inversion windows, or other points of interest.',
        parameters: {
          type: 'object',
          properties: {
            time: {
              type: 'number',
              description: 'Trace time-unit timestamp.',
            },
            note: {
              type: 'string',
              description: 'Short annotation label shown on the Marks panel.',
            },
          },
          required: ['time', 'note'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_QUERY_RAW_METRIC,
        description:
          'Read the underlying per-task metric series for the current '
          + 'Statistics scope (cursor range when Limit to C1–Cn is on). '
          + 'Returns JSON samples — not a GUI change. Metrics: '
          + 'priority_inheritance, execution, migrations, blocking, '
          + 'sync, findings, activation (release latency vs the ideal '
          + 'periodic grid), ready_gap (time ready but not running — '
          + 'starvation), switch_reason (voluntary vs forced off-CPU '
          + 'switch counts), interrupt_latency (deadline-to-handler '
          + 'samples by core and IRQ; task may be *). '
          + 'Use blocking for off-CPU wait. Do not pass latency; '
          + 'that name is ambiguous.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description:
                'Task display name (e.g. Low[266]), merge key, or numeric task id. Use * for interrupt_latency.',
            },
            metric: {
              type: 'string',
              enum: [...AI_RAW_METRIC_NAMES],
              description: 'Which series to return.',
            },
          },
          required: ['metric'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_EXPORT_REPORT,
        description:
          'Download a report bundling Analysis Findings, the AI '
          + 'conversation (including mermaid diagrams), annotations, '
          + 'and the current GUI state (cursors, highlight, view).',
        parameters: {
          type: 'object',
          properties: {
            format: {
              type: 'string',
              enum: ['html', 'csv', 'json'],
              description:
                'html (default), csv, or json (full investigation '
                + 'package — see export_investigation).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CLEAR_MARKS,
        description:
          'Clear timeline clutter before focusing a new issue. '
          + 'all = annotations + cursors (default). everything also '
          + 'clears bookmarks and measurements.',
        parameters: {
          type: 'object',
          properties: {
            what: {
              type: 'string',
              enum: [...AI_CLEAR_MARKS_TARGETS],
              description:
                'annotations, cursors, bookmarks, all '
                + '(annotations+cursors), or everything.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_RESET_VIEW,
        description:
          'Fit the timeline to the full trace span and clear the '
          + 'task highlight. Does not remove cursors or annotations.',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_SEARCH_TIMELINE,
        description:
          'Search the trace like Find (Ctrl+F). Returns matching '
          + 'timestamps for task names, STI/tag notes, intervals, '
          + 'lifecycle events, sync pointers, or migrations. A tag query '
          + '(by channel id or alias, e.g. "memory usage") also returns '
          + 'that channel\'s value stats (count/min/avg/max/p50/p95/p99) '
          + 'in tag_channels, trace-wide — use it to answer a peak/min/avg '
          + 'question about a tag, not just to locate occurrences.',
        parameters: {
          type: 'object',
          properties: {
            query: {
              type: 'string',
              description: 'Text, tag alias (e.g. memory usage), channel ID, tag value, pointer, or task name.',
            },
            mode: {
              type: 'string',
              enum: [...AI_FIND_MODES],
              description:
                'contains (default), exact, regex, sti, tags, '
                + 'intervals, lifecycle, pointers, migrations.',
            },
          },
          required: ['query'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_TRIGGER_COMPARE,
        description:
          'Compare two loaded trace tabs (Trace Compare). Returns '
          + 'diff tables as CSV. Optional tab names or 0-based indices.',
        parameters: {
          type: 'object',
          properties: {
            tab_a: {
              type: 'string',
              description: 'First tab name or 0-based tab index (default 0).',
            },
            tab_b: {
              type: 'string',
              description: 'Second tab name or 0-based tab index (default 1).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_INVESTIGATE,
        description:
          'Build a structured investigation context for one Analysis '
          + 'Finding (hypotheses, evidence chain, suggested next tools). '
          + 'Call this first during Investigate / Root cause workflows. '
          + 'finding_id may be the finding id, 1-based index, or title '
          + 'substring; omit to focus the top warning/error.',
        parameters: {
          type: 'object',
          properties: {
            finding_id: {
              type: 'string',
              description:
                'Finding id (e.g. thrashing), 1-based index, '
                + 'or title substring. Empty = top actionable finding.',
            },
            depth: {
              type: 'integer',
              description: 'Investigation depth 1–5 (default 2).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_DETECT_ANOMALIES,
        description:
          'Rank Analysis Findings as Critical / Warning / Info anomalies '
          + '(WCET spikes, thrashing, blocking, inversion, deadlines, …).',
        parameters: {
          type: 'object',
          properties: {
            limit: {
              type: 'integer',
              description: 'Max anomalies to return (1–40, default 10).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CORRELATE_EVENTS,
        description:
          'Cross-task/cross-metric timeline correlation for a task: '
          + 'merge blocking, execution, migrations, sync, priority '
          + 'inheritance, and Find hits into one ordered event list.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description: 'Task display name, id, or merge key.',
            },
            around_time: {
              type: 'number',
              description: 'Optional center time (trace units).',
            },
            window: {
              type: 'number',
              description: 'Half-width around around_time (trace units).',
            },
          },
          required: ['task'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_FIND_CRITICAL_PATH,
        description:
          'Build a preempt/block/mutex critical path for a task around '
          + 'a timestamp by correlating blocking, sync, priority, execution, '
          + 'and migration events.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description: 'Task display name, id, or merge key.',
            },
            timestamp: {
              type: 'number',
              description: 'Optional center time (trace units).',
            },
            window: {
              type: 'number',
              description: 'Half-width around timestamp (default 2000).',
            },
          },
          required: ['task'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_COMPARE_PERFORMANCE,
        description:
          'Structured performance deltas between two open tabs '
          + '(regression rules + confidence). Prefer this over raw CSV '
          + 'when explaining A vs B; trigger_compare still opens the dialog.',
        parameters: {
          type: 'object',
          properties: {
            tab_a: {
              type: 'string',
              description: 'Baseline A tab (index or name).',
            },
            tab_b: {
              type: 'string',
              description: 'Candidate B tab (index or name).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_GENERATE_REPORT,
        description:
          'Build a typed engineering markdown report from Analysis '
          + 'Findings (executive / performance / root_cause / regression / '
          + 'optimization / bug / ci). Does not save a file — call '
          + 'export_report afterward to download HTML/CSV.',
        parameters: {
          type: 'object',
          properties: {
            report_type: {
              type: 'string',
              description:
                'executive|performance|root_cause|regression|'
                + 'optimization|bug|ci',
            },
            finding_id: {
              type: 'string',
              description: 'Optional focus finding id / index / title.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CHECK_BUDGET,
        description:
          'Compare per-task WCET / response / deadline metrics against '
          + 'optional budgets. Omit tasks to let the host build rows from '
          + 'Analysis Findings task names.',
        parameters: {
          type: 'object',
          properties: {
            budgets: {
              type: 'object',
              description: 'Map of task → {wcet_us, response_us, deadline_us} (values in microseconds).',
            },
            tasks: {
              type: 'array',
              description:
                'Optional metric rows: {task, wcet_us?, response_us?, '
                + 'deadline_us?, exec_max_us?, blocking_max_us?} '
                + '(*_us fields in microseconds).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_OPTIMIZE,
        description:
          'Evidence-backed optimization / mitigation ideas from Analysis '
          + 'Findings (labelled as estimates, not measured behavior).',
        parameters: {
          type: 'object',
          properties: {
            limit: {
              type: 'integer',
              description: 'Max recommendations (1–20, default 5).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_REGRESSION_EXPLAIN,
        description:
          'Explain the primary A vs B regression after comparing two '
          + 'open tabs (runs compare_performance then narrates).',
        parameters: {
          type: 'object',
          properties: {
            tab_a: {
              type: 'string',
              description: 'Baseline A tab (index or name).',
            },
            tab_b: {
              type: 'string',
              description: 'Candidate B tab (index or name).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_BOOKMARK_FINDING,
        description:
          'Pin a semantic investigation annotation at a timestamp '
          + '(root_cause / evidence / correlated / reference). GUI mutate.',
        parameters: {
          type: 'object',
          properties: {
            time: {
              type: 'number',
              description: 'Trace time-unit timestamp.',
            },
            kind: {
              type: 'string',
              enum: [...AI_BOOKMARK_KINDS],
              description: 'root_cause | evidence | correlated | reference',
            },
            note: {
              type: 'string',
              description: 'Optional short note appended to the label.',
            },
          },
          required: ['time', 'kind'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_WHAT_IF,
        description:
          'Heuristic what-if simulation from measured execution slices, '
          + 'migrations, off-CPU gaps, and core util (not an RTOS kernel).',
        parameters: {
          type: 'object',
          properties: {
            change: {
              type: 'string',
              description:
                'Proposed change, e.g. pin CS[28] to Core_0, '
                + 'raise priority, reduce mutex contention 50%.',
            },
            task: {
              type: 'string',
              description: 'Optional focus task (inferred from change when omitted).',
            },
          },
          required: ['change'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_OPTIMIZE_EXPERIMENT,
        description:
          'Run a small set of automatic optimization experiments '
          + '(pin/priority/contention/migration) via the heuristic '
          + 'simulator and rank by estimated cost improvement.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description: 'Focus task (defaults from top finding).',
            },
            limit: {
              type: 'integer',
              description: 'Max experiments (1–12, default 5).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ANALYZE_TRACES,
        description:
          'Rank all loaded trace tabs by scheduling behavior '
          + '(load balance, migrations, missed ticks).',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_BASELINE_SCORE,
        description:
          'Score current per-task metrics (WCET, blocking, '
          + 'migrations, response) against a stored historical '
          + 'baseline; flags entries where |z| > 2.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description: 'Optional focus task filter.',
            },
            baseline: {
              type: 'object',
              description:
                "Optional baseline profile object (defaults to the host's stored profile).",
            },
            snapshot: {
              type: 'object',
              description:
                'Optional {tasks: {task: {wcet_us, blocking_us, migrations, response_us}}} '
                + 'snapshot (*_us in microseconds; defaults to the host\'s current '
                + 'trace metrics).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_RECOMMEND_EXPERIMENTS,
        description:
          'Suggest validation experiments (simulation / firmware / '
          + 'measurement) for a finding or task, using heuristics '
          + '(thrash→pin, mutex→shorten critical section, etc.).',
        parameters: {
          type: 'object',
          properties: {
            finding_id: {
              type: 'string',
              description: 'Finding id / index / title substring.',
            },
            task: {
              type: 'string',
              description: 'Optional focus task.',
            },
            limit: {
              type: 'integer',
              description: 'Max experiments (1–20, default 5).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_EXPORT_INVESTIGATION,
        description:
          'Download the completed investigation (finding, tools '
          + 'run, queries, evidence, conclusion, confidence, '
          + 'alternatives) as a JSON package.',
        parameters: {
          type: 'object',
          properties: {
            finding_id: {
              type: 'string',
              description: 'Finding id / index / title substring.',
            },
            conclusion: {
              type: 'string',
              description: 'Short investigation conclusion text.',
            },
            tools_run: {
              type: 'array',
              items: { type: 'string' },
              description: 'Tool names already executed.',
            },
            evidence_times: {
              type: 'array',
              items: { type: 'number' },
              description: 'Evidence timestamps for cursor replay.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_DETECT_PRIORITY_INVERSION,
        description:
          'Scan priority-inheritance boost episodes flagged as '
          + 'inversion suspects (L/M/H pattern) and return '
          + 'high/medium/low task, mutex, time, and duration for each.',
        parameters: {
          type: 'object',
          properties: {
            task: {
              type: 'string',
              description:
                'Optional focus task (low or medium task name); omit to scan all tasks.',
            },
            window: {
              type: 'number',
              description:
                'Optional minimum episode duration (ns) to ignore trivial boosts.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_FIND_RELATED_FINDINGS,
        description:
          'Relate Analysis Findings by shared task, metric keyword, '
          + 'evidence-time proximity, or severity adjacency.',
        parameters: {
          type: 'object',
          properties: {
            finding_id: {
              type: 'string',
              description: 'Focus finding id / index / title substring.',
            },
            task: {
              type: 'string',
              description: 'Optional task filter.',
            },
            metric: {
              type: 'string',
              description:
                'Optional metric filter: priority_inheritance|execution|migrations|blocking|sync|findings.',
            },
            window: {
              type: 'number',
              description:
                'Optional evidence-time proximity window (ns) relative to the focus finding.',
            },
            limit: {
              type: 'integer',
              description: 'Max related findings (1–40, default 10).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_COMPARE_TASKS,
        description:
          "Compare two tasks' execution / blocking / migrations / "
          + 'priority-inheritance metrics side by side with deltas.',
        parameters: {
          type: 'object',
          properties: {
            task_a: {
              type: 'string',
              description: 'First task display name, id, or merge key.',
            },
            task_b: {
              type: 'string',
              description: 'Second task display name, id, or merge key.',
            },
            metrics: {
              type: 'array',
              items: { type: 'string' },
              description:
                'Optional subset of execution|blocking|migrations|priority_inheritance (default all).',
            },
          },
          required: ['task_a', 'task_b'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_EXPLAIN_FINDING,
        description:
          'Explain one Analysis Finding at quick, technical, or deep '
          + 'level. Host-side: uses the finding text plus hypotheses.',
        parameters: {
          type: 'object',
          properties: {
            finding_id: {
              type: 'string',
              description: 'Finding id, 1-based index, or title substring.',
            },
            level: {
              type: 'string',
              enum: ['quick', 'technical', 'deep'],
              description: 'Explanation depth (default technical).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_INTERPRET_QUERY,
        description:
          'Turn a free-form question into an explicit investigation '
          + 'scope (mode, areas, finding_id) before running tools.',
        parameters: {
          type: 'object',
          properties: {
            question: {
              type: 'string',
              description: "The user's natural-language question.",
            },
          },
          required: ['question'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_VALIDATE_EXPERIMENT,
        description:
          'Compare expected experiment deltas (percent) with actual '
          + 'A vs B / what-if results. Returns VALIDATED / PARTIALLY '
          + 'VALIDATED / DISPROVED.',
        parameters: {
          type: 'object',
          properties: {
            expected: {
              type: 'object',
              description: 'Metric → expected signed percent change.',
            },
            actual: {
              type: 'object',
              description: 'Metric → measured signed percent change.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_MANAGE_HYPOTHESES,
        description:
          'Mark one investigation hypothesis as supported, possible, '
          + 'rejected, or need_evidence.',
        parameters: {
          type: 'object',
          properties: {
            hypothesis_id: {
              type: 'string',
              description: 'Hypothesis id (h1), 1-based index, or name.',
            },
            status: {
              type: 'string',
              enum: ['supported', 'possible', 'rejected', 'need_evidence'],
              description: 'supported | possible | rejected | need_evidence.',
            },
            reason: {
              type: 'string',
              description: 'Optional why this status was chosen.',
            },
            finding_id: {
              type: 'string',
              description: 'Finding to load hypotheses from if omitted.',
            },
          },
          required: ['hypothesis_id', 'status'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_PLAN_INVESTIGATION,
        description:
          'Plan the cheapest tool sequence and rank hypotheses before '
          + 'running the rest of an investigation.',
        parameters: {
          type: 'object',
          properties: {
            question: { type: 'string' },
            finding_id: { type: 'string' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_SUGGEST_SCOPE,
        description: 'Recommend task / related tasks / time window before Limit to C1–Cn.',
        parameters: {
          type: 'object',
          properties: { question: { type: 'string' } },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_DETECT_CONTRADICTIONS,
        description: 'Test whether current metrics/findings contradict the leading hypothesis.',
        parameters: {
          type: 'object',
          properties: {
            hypothesis: { type: 'string' },
            metrics: { type: 'object' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY,
        description: 'Decide whether to STOP INVESTIGATION, continue, or revise the hypothesis.',
        parameters: {
          type: 'object',
          properties: {
            tools_run: { type: 'array', items: { type: 'string' } },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CLUSTER_FINDINGS,
        description: 'Group related Analysis Findings into one incident.',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_GENERATE_FINGERPRINT,
        description: 'Compact scheduling/sync/timing signature of this trace.',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_FIND_SIMILAR_INVESTIGATIONS,
        description: 'Match this trace fingerprint against recorded outcomes.',
        parameters: {
          type: 'object',
          properties: { limit: { type: 'integer' } },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_REGRESSION_LOCALIZE,
        description: 'Localize A vs B execution inflation to a task and time region.',
        parameters: {
          type: 'object',
          properties: {
            label_a: { type: 'string' },
            label_b: { type: 'string' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_BUILD_CAUSAL_CHAIN,
        description:
          'Build a causal/correlated/temporal chain. Correlation is never silently treated as causation.',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_GENERATE_EXPERIMENT_PLAN,
        description: 'Propose ranked firmware / what-if experiments.',
        parameters: {
          type: 'object',
          properties: {
            task: { type: 'string' },
            limit: { type: 'integer' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_RECORD_EXPERIMENT_OUTCOME,
        description: 'Store predicted vs actual experiment results to improve future recommendations.',
        parameters: {
          type: 'object',
          properties: {
            change: { type: 'string' },
            predicted: { type: 'string' },
            actual: { type: 'string' },
            quality: { type: 'string' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY,
        description:
          'Order Analysis Findings in time into a happens-before chain (heuristic; not a kernel replay).',
        parameters: { type: 'object', properties: { task: { type: 'string' } } },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH,
        description:
          'Build a task/resource dependency graph from BTF sync holds, preemption chains, migrations, and priority inheritance (falls back to finding wording). Optional task keeps a 2-hop neighborhood and lists upstream tasks.',
        parameters: { type: 'object', properties: { task: { type: 'string' } } },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_DECOMPOSE_RESPONSE_TIME,
        description:
          'Split delay into mutex, preemption, migration, execution, and scheduler shares (relative magnitudes).',
        parameters: { type: 'object', properties: { task: { type: 'string' } } },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_RANK_ROOT_CAUSES,
        description: 'Rank likely root causes from findings or hypotheses.',
        parameters: { type: 'object', properties: {} },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_VERIFY_CLAIM,
        description:
          'Check a causal claim against findings and optional cursor scope. '
          + 'Always pass claim as a non-empty string stating the hypothesis '
          + 'to verify. Verdict: confirmed | rejected | inconclusive.',
        parameters: {
          type: 'object',
          properties: {
            claim: {
              type: 'string',
              description:
                'Required. The hypothesis or causal statement to verify '
                + '(for example "mutex hold blocks Low[266]").',
            },
            claim_type: { type: 'string' },
            subject: { type: 'string' },
            object: { type: 'string' },
            evidence: {
              type: 'array',
              items: { type: ['string', 'number'] },
              description: 'Optional jump:TIME values in trace_time_unit.',
            },
          },
          required: ['claim'],
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CHALLENGE_CONCLUSION,
        description:
          'List alternative mechanisms and missing evidence for a conclusion. '
          + 'Pass conclusion as a non-empty string when possible.',
        parameters: {
          type: 'object',
          properties: {
            conclusion: {
              type: 'string',
              description: 'The conclusion or claim to challenge.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_INVESTIGATION_MEMORY,
        description:
          'Store or recall similar past investigations (Desktop [ai] investigation_memory / Web localStorage).',
        parameters: {
          type: 'object',
          properties: {
            action: { type: 'string', enum: ['recall', 'store', 'save', 'add'] },
            record: { type: 'object' },
            limit: { type: 'integer' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CLUSTER_INCIDENTS,
        description: 'Cluster findings into incidents by time proximity.',
        parameters: {
          type: 'object',
          properties: {
            window_ns: {
              type: 'number',
              description: 'Clustering half-window in nanoseconds (_ns).',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_CLOSE_INVESTIGATION,
        description: 'Close the investigation with a conclusion and confidence.',
        parameters: {
          type: 'object',
          properties: {
            conclusion: { type: 'string' },
            confidence: {
              type: 'string',
              enum: ['high', 'medium', 'low'],
              description: 'Confidence band: high | medium | low.',
            },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ANALYZE_DISTRIBUTION,
        description:
          'Percentiles (p50/p90/p95/p99/p99.9), stddev, CV, and 3-sigma outlier rate for BTF execution, blocking, priority-inheritance, or tick samples; caller values; or finding magnitudes.',
        parameters: {
          type: 'object',
          properties: {
            values: { type: 'array', items: { type: 'number' } },
            metric: {
              type: 'string',
              enum: ['auto', 'execution', 'blocking', 'priority_inheritance', 'tick'],
            },
            task: { type: 'string' },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_ANALYZE_PERIODICITY,
        description:
          'Period and jitter for tick/STI/ISR/timer/task-release timestamps: expected vs p50/p99/max, RMS and peak-to-peak, and a kind (period drift / release jitter / execution-time variation / scheduler interference).',
        parameters: {
          type: 'object',
          properties: {
            times: { type: 'array', items: { type: 'number' } },
            expected: { type: 'number' },
            source: {
              type: 'string',
              enum: ['auto', 'tick', 'sti', 'isr', 'timer', 'release'],
            },
            task: { type: 'string' },
            durations: { type: 'array', items: { type: 'number' } },
          },
        },
      },
    },
    {
      type: 'function',
      function: {
        name: AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT,
        description: 'Compact findings, hypotheses, tools, and conclusion.',
        parameters: {
          type: 'object',
          properties: {
            conclusion: { type: 'string' },
            tools_run: { type: 'array', items: { type: 'string' } },
          },
        },
      },
    },
  ]).filter(t => !hidden.has(String(t?.function?.name || '')))
}

export function parseToolArguments(raw) {
  if (raw == null) return {}
  if (typeof raw === 'object' && !Array.isArray(raw)) return { ...raw }
  const text = String(raw).trim()
  if (!text) return {}
  try {
    const data = JSON.parse(text)
    return data && typeof data === 'object' && !Array.isArray(data) ? data : {}
  } catch {
    return {}
  }
}

export function messageContentText(content) {
  if (content == null) return ''
  if (typeof content === 'string') return content.trim()
  if (Array.isArray(content)) {
    return content.map((item) => {
      if (typeof item === 'string') return item
      if (item && typeof item === 'object') return String(item.text || item.content || '')
      return ''
    }).filter(Boolean).join('\n').trim()
  }
  return String(content).trim()
}

/** Best-effort text from an OpenAI-compatible assistant choice. */
export function assistantMessageText(message = null, choice = null) {
  const msg = message && typeof message === 'object' ? message : {}
  const choice0 = choice && typeof choice === 'object' ? choice : {}
  for (const src of [
    msg.content,
    msg.refusal,
    msg.reasoning_content,
    msg.reasoning,
    choice0.text,
    choice0.content,
  ]) {
    const text = messageContentText(src)
    if (text) return text
  }
  return ''
}

function choiceFinishReason(choice) {
  if (!choice || typeof choice !== 'object') return ''
  for (const key of ['finish_reason', 'finishReason']) {
    const val = choice[key]
    if (val != null && String(val).trim()) return String(val).trim().toLowerCase()
  }
  return ''
}

function choice0FromChatBody(body) {
  const choices = body && typeof body === 'object' ? body.choices : null
  return Array.isArray(choices) && choices[0] && typeof choices[0] === 'object'
    ? choices[0]
    : {}
}

export function isMalformedFunctionCallFinish(body) {
  const compact = (choiceFinishReason(choice0FromChatBody(body)) || '')
    .replace(/[_\s-]/g, '')
  return compact.includes('malformedfunction') || compact.includes('functioncallfilter')
}

export const AI_MALFORMED_FUNCTION_CALL_NUDGE = (
  'Your last function call was rejected as malformed. '
  + 'Answer in plain text now. Do not call tools.'
)

function usageCompletionTokens(body) {
  const usage = body && typeof body === 'object' ? body.usage : null
  if (!usage || typeof usage !== 'object') return -1
  for (const key of ['completion_tokens', 'completionTokens', 'output_tokens']) {
    if (!(key in usage)) continue
    const n = Number.parseInt(usage[key], 10)
    if (Number.isFinite(n)) return n
  }
  return -1
}

/**
 * Human-readable error when a chat reply has no text and no tool calls.
 * Avoid snake_case that Markdown italicizes in the AI log.
 */
export function emptyChatCompletionError(body, { hadTools = false } = {}) {
  const choice0 = choice0FromChatBody(body)
  const reason = choiceFinishReason(choice0) || 'unknown'
  const tokens = usageCompletionTokens(body)
  const model = body && typeof body === 'object' ? String(body.model || '').trim() : ''
  const modelBit = model ? ` model=${model}` : ''
  const tokenBit = tokens >= 0 ? ` completion tokens=${tokens}` : ''

  if (reason === 'content_filter' || reason === 'safety') {
    return `The provider blocked the reply (safety / content filter).${modelBit}`
  }

  const tips = [
    `The model returned an empty assistant message (finish reason=${reason}${tokenBit}${modelBit}).`,
    'This is a known Gemini OpenAI-compat quirk with large prompts or tool calls.',
    'Retry, switch to a fuller model (for example gemini-2.5-flash), or narrow the Statistics scope.',
  ]
  if (hadTools) {
    tips.push(
      'Agent templates send tools; a plain Ask without tools may work when a lite model stalls.',
    )
  }
  return tips.join(' ')
}

export function isEmptyAssistantMessageError(msg) {
  return String(msg || '').toLowerCase().includes('empty assistant message')
}

export const GEMINI_SKIP_THOUGHT_SIGNATURE = 'skip_thought_signature_validator'

export function thoughtSignatureFromObj(obj) {
  if (!obj || typeof obj !== 'object') return ''
  for (const key of ['thought_signature', 'thoughtSignature']) {
    const val = obj[key]
    if (typeof val === 'string' && val.trim()) return val.trim()
  }
  const extra = obj.extra_content
  if (extra && typeof extra === 'object') {
    const google = extra.google && typeof extra.google === 'object' ? extra.google : {}
    for (const src of [google, extra]) {
      for (const key of ['thought_signature', 'thoughtSignature']) {
        const val = src[key]
        if (typeof val === 'string' && val.trim()) return val.trim()
      }
    }
  }
  const fn = obj.function
  if (fn && typeof fn === 'object') {
    for (const key of ['thought_signature', 'thoughtSignature']) {
      const val = fn[key]
      if (typeof val === 'string' && val.trim()) return val.trim()
    }
  }
  return ''
}

export function geminiThoughtExtraContent(signature) {
  return { google: { thought_signature: String(signature) } }
}

export function attachThoughtSignature(call, signature) {
  const sig = String(signature || '').trim()
  if (!sig || !call || typeof call !== 'object') return call
  const extra = call.extra_content && typeof call.extra_content === 'object'
    ? { ...call.extra_content }
    : {}
  const google = extra.google && typeof extra.google === 'object'
    ? { ...extra.google }
    : {}
  google.thought_signature = sig
  extra.google = google
  call.extra_content = extra
  return call
}

export function needsGeminiThoughtSignatures({ baseUrl = '', model = '', preset = '' } = {}) {
  void model
  const blob = `${baseUrl} ${preset}`.toLowerCase()
  return blob.includes('generativelanguage') || blob.includes('gemini')
}

export function ensureGeminiThoughtSignatures(messages) {
  const out = []
  for (const msg of messages || []) {
    if (!msg || typeof msg !== 'object') continue
    if (String(msg.role || '') !== 'assistant') {
      out.push(msg)
      continue
    }
    const calls = msg.tool_calls
    if (!Array.isArray(calls) || !calls.length) {
      out.push(msg)
      continue
    }
    const copied = { ...msg }
    copied.tool_calls = calls.map((call, i) => {
      if (!call || typeof call !== 'object') return call
      const c = { ...call }
      if (c.function && typeof c.function === 'object') c.function = { ...c.function }
      let sig = thoughtSignatureFromObj(c)
      if (i === 0 && !sig) sig = GEMINI_SKIP_THOUGHT_SIGNATURE
      if (sig) attachThoughtSignature(c, sig)
      return c
    })
    out.push(copied)
  }
  return out
}

function extractedToolCall({ id, name, arguments: args, signature = '' }) {
  const item = { id, name, arguments: args }
  if (signature) item.thought_signature = signature
  return item
}

function rawToolCallName(obj) {
  if (!obj || typeof obj !== 'object') return ''
  const fn = obj.function && typeof obj.function === 'object' ? obj.function : {}
  let name = String(fn.name || obj.name || obj.tool || '').trim()
  if (name) return name
  for (const key of ['function_call', 'functionCall']) {
    const nested = obj[key]
    if (nested && typeof nested === 'object') {
      name = String(nested.name || '').trim()
      if (name) return name
    }
  }
  const extra = obj.extra_content
  if (extra && typeof extra === 'object') {
    const google = extra.google && typeof extra.google === 'object' ? extra.google : {}
    for (const src of [google, extra]) {
      for (const key of ['function_call', 'functionCall']) {
        const nested = src[key]
        if (nested && typeof nested === 'object') {
          name = String(nested.name || '').trim()
          if (name) return name
        }
      }
      name = String(src.name || '').trim()
      if (name) return name
    }
  }
  return ''
}

/** Canonical tool name (namespace / `nextstep:` junk stripped, near-misses mapped). */
function toolCallName(obj) {
  return canonicalToolName(rawToolCallName(obj))
}

function toolCallId(obj, index) {
  if (!obj || typeof obj !== 'object') return `call_${index}`
  return String(obj.id || '').trim() || `call_${index}`
}

export function extractToolCalls(message) {
  if (!message || typeof message !== 'object') return []
  const out = []
  let calls = message.tool_calls
  if (typeof calls === 'string') {
    try { calls = JSON.parse(calls) } catch { calls = [] }
  }
  if (Array.isArray(calls)) {
    calls.forEach((call, i) => {
      if (!call || typeof call !== 'object') return
      const fn = call.function && typeof call.function === 'object' ? call.function : {}
      const rawName = rawToolCallName(call)
      const name = canonicalToolName(rawName)
      if (!name) return
      if (!AI_VIEWER_TOOL_NAMES.includes(name) && looksLikeNextstepPseudoTool(rawName)) return
      out.push(extractedToolCall({
        id: toolCallId(call, i),
        name,
        arguments: parseToolArguments(fn.arguments ?? call.arguments ?? call.args ?? call.input),
        signature: thoughtSignatureFromObj(call),
      }))
    })
  }
  const legacy = message.function_call
  if (legacy && typeof legacy === 'object' && legacy.name) {
    const legacyRaw = String(legacy.name).trim()
    const legacyName = canonicalToolName(legacyRaw)
    if (legacyName && !(!AI_VIEWER_TOOL_NAMES.includes(legacyName)
        && looksLikeNextstepPseudoTool(legacyRaw))) {
      out.push(extractedToolCall({
        id: String(legacy.id || 'call_0'),
        name: legacyName,
        arguments: parseToolArguments(legacy.arguments),
        signature: thoughtSignatureFromObj(legacy),
      }))
    }
  }
  if (Array.isArray(message.content)) {
    message.content.forEach((part, i) => {
      if (!part || typeof part !== 'object') return
      const ptype = String(part.type || '')
      const nested = (part.functionCall && typeof part.functionCall === 'object')
        ? part.functionCall
        : ((part.function_call && typeof part.function_call === 'object')
          ? part.function_call
          : null)
      if (!['tool_use', 'function_call', 'tool_call', 'functionCall'].includes(ptype)
          && !(nested && nested.name)) return
      const partRaw = rawToolCallName(part)
      const name = canonicalToolName(partRaw)
      if (!name) return
      if (!AI_VIEWER_TOOL_NAMES.includes(name) && looksLikeNextstepPseudoTool(partRaw)) return
      out.push(extractedToolCall({
        id: String(part.id || '').trim() || `part_${i}`,
        name,
        arguments: parseToolArguments(
          part.input ?? part.arguments ?? part.args ?? nested?.args ?? nested?.arguments),
        signature: thoughtSignatureFromObj(part),
      }))
    })
  }
  if (out.length && !String(out[0].thought_signature || '').trim()) {
    let fallback = thoughtSignatureFromObj(message)
    if (!fallback && Array.isArray(message.content)) {
      for (const part of message.content) {
        fallback = thoughtSignatureFromObj(part)
        if (fallback) break
      }
    }
    if (fallback) out[0].thought_signature = fallback
  }
  return out
}

function btftoolFenceRe() {
  return /```(?:btftool|tool_call|tool-call)\s*\n(.*?)```/gis
}

function xmlToolRe() {
  return /<tool_call>\s*([\s\S]*?)\s*<\/tool_call>/gi
}

function loadsJsonValues(body) {
  const src = String(body || '').trim()
  if (!src) return []
  try {
    return [JSON.parse(src)]
  } catch { /* NDJSON / multi-value fence */ }
  const out = []
  let i = 0
  const n = src.length
  while (i < n) {
    while (i < n && /\s/.test(src[i])) i += 1
    if (i >= n) break
    const decoded = decodeOneJson(src, i)
    if (!decoded) break
    out.push(decoded.value)
    i = decoded.end
  }
  return out
}

function decodeOneJson(src, start) {
  let i = start
  while (i < src.length && /\s/.test(src[i])) i += 1
  if (i >= src.length) return null
  const ch = src[i]
  if (ch === '{' || ch === '[') {
    let depth = 0
    let inStr = false
    let esc = false
    for (let j = i; j < src.length; j++) {
      const c = src[j]
      if (inStr) {
        if (esc) { esc = false; continue }
        if (c === '\\') { esc = true; continue }
        if (c === '"') inStr = false
        continue
      }
      if (c === '"') { inStr = true; continue }
      if (c === '{' || c === '[') depth += 1
      else if (c === '}' || c === ']') {
        depth -= 1
        if (depth === 0) {
          try {
            return { value: JSON.parse(src.slice(i, j + 1)), end: j + 1 }
          } catch {
            return null
          }
        }
      }
    }
    return null
  }
  const rest = src.slice(i)
  const m = rest.match(/^(true|false|null|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/)
  if (!m) return null
  try {
    return { value: JSON.parse(m[1]), end: i + m[1].length }
  } catch {
    return null
  }
}

function toolCallFromObj(obj, idx) {
  if (!obj || typeof obj !== 'object') return null
  let name = String(obj.name || obj.tool || '').trim()
  const fn = obj.function && typeof obj.function === 'object' ? obj.function : null
  let args
  if (fn) {
    name = name || String(fn.name || '').trim()
    args = parseToolArguments(fn.arguments ?? obj.arguments)
  } else {
    args = obj.arguments || obj.parameters || obj.args
    if (!args || typeof args !== 'object' || Array.isArray(args)) {
      args = parseToolArguments(args)
    }
    if (!args || !Object.keys(args).length) {
      args = Object.fromEntries(
        Object.entries(obj).filter(([k]) => !['name', 'tool', 'function', 'id', 'type'].includes(k)),
      )
    }
  }
  name = canonicalToolName(name)
  if (!AI_VIEWER_TOOL_NAMES.includes(name)) return null
  const checked = validateToolCall(name, args)
  if (checked.error) return null
  return { id: `text_${idx}`, name, arguments: checked.args || args }
}

export function parseToolCallsFromText(text) {
  const out = []
  const seen = new Set()
  const add = (obj) => {
    const call = toolCallFromObj(obj, out.length)
    if (!call) return
    const key = `${call.name}:${JSON.stringify(call.arguments)}`
    if (seen.has(key)) return
    seen.add(key)
    out.push(call)
  }
  const src = String(text || '')
  for (const m of src.matchAll(btftoolFenceRe())) {
    for (const data of loadsJsonValues(m[1])) {
      if (Array.isArray(data)) data.forEach(add)
      else add(data)
    }
  }
  for (const m of src.matchAll(xmlToolRe())) {
    const body = String(m[1] || '').trim()
    try {
      add(JSON.parse(body))
      continue
    } catch { /* try name\\njson */ }
    const nl = body.indexOf('\n')
    if (nl > 0) {
      try {
        add({ name: body.slice(0, nl).trim(), arguments: JSON.parse(body.slice(nl + 1)) })
      } catch { /* ignore */ }
    }
  }
  return out
}

function stableToolKey(call) {
  const args = call.arguments && typeof call.arguments === 'object' ? call.arguments : {}
  const sorted = {}
  for (const k of Object.keys(args).sort()) sorted[k] = args[k]
  return `${call.name}:${JSON.stringify(sorted)}`
}

export function mergeToolCalls(structured, fromText) {
  const out = []
  const seen = new Set()
  for (const call of [...(structured || []), ...(fromText || [])]) {
    if (!call || !call.name) continue
    const key = stableToolKey(call)
    if (seen.has(key)) continue
    seen.add(key)
    out.push({ ...call })
  }
  return out
}

export function stripParsedToolMarkup(text) {
  return String(text || '')
    .replace(btftoolFenceRe(), '')
    .replace(xmlToolRe(), '')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
}

export function formatToolResultContent(result) {
  return JSON.stringify(result)
}

export function canonicalAssistantToolMessage(content, toolCalls) {
  const callsOut = []
  ;(toolCalls || []).forEach((call, i) => {
    if (!call || typeof call !== 'object') return
    const name = String(call.name || '').trim()
    if (!name) return
    const id = toolCallId(call, i)
    const args = call.arguments
    const argS = typeof args === 'string'
      ? args
      : JSON.stringify(args && typeof args === 'object' ? args : {})
    const entry = {
      id,
      type: 'function',
      function: { name, arguments: argS },
    }
    const sig = String(call.thought_signature || '').trim() || thoughtSignatureFromObj(call)
    if (sig) attachThoughtSignature(entry, sig)
    callsOut.push(entry)
  })
  const text = messageContentText(content)
  const msg = { role: 'assistant', content: text || null }
  if (callsOut.length) msg.tool_calls = callsOut
  return msg
}

export function toolResultMessage({ toolCallId, name, content } = {}) {
  const cid = String(toolCallId || '').trim() || 'call_0'
  const fname = String(name || '').trim()
  let body
  if (typeof content === 'string') body = content
  else if (content && typeof content === 'object') body = formatToolResultContent(content)
  else body = formatToolResultContent({ ok: false, message: String(content ?? '') })
  const out = { role: 'tool', tool_call_id: cid, content: body }
  if (fname) out.name = fname
  return out
}

/** Gemini OpenAI-compat requires function_response.name on role=tool. */
export function normalizeToolChatMessages(messages) {
  const out = []
  let unused = []
  for (const msg of messages || []) {
    if (!msg || typeof msg !== 'object') continue
    const role = String(msg.role || '')
    if (role === 'assistant') {
      const extracted = extractToolCalls(msg)
      if (extracted.length) {
        const canon = canonicalAssistantToolMessage(msg.content, extracted)
        out.push(canon)
        unused = extractToolCalls(canon)
          .map(c => ({ id: String(c.id || ''), name: String(c.name || '').trim() }))
          .filter(c => c.id && c.name)
      } else {
        out.push({ ...msg })
        unused = []
      }
      continue
    }
    if (role === 'tool') {
      const copied = { ...msg }
      let cid = String(copied.tool_call_id || copied.id || '').trim()
      let name = String(copied.name || '').trim() || toolCallName(copied)
      if (!name && cid) {
        const idx = unused.findIndex(u => u.id === cid)
        if (idx >= 0) {
          name = unused[idx].name
          unused.splice(idx, 1)
        }
      }
      if (!name && unused.length) {
        const next = unused.shift()
        name = next.name
        if (!cid) cid = next.id
      } else if (name && cid) {
        unused = unused.filter(u => u.id !== cid)
      }
      if (cid) copied.tool_call_id = cid
      if (name) copied.name = name
      out.push(copied)
      continue
    }
    out.push({ ...msg })
  }
  return out
}

function asFloatList(value) {
  if (!Array.isArray(value)) return []
  const out = []
  for (const item of value) {
    const n = asScalarNumber(item)
    if (n != null) out.push(n)
  }
  return out
}

/** Coerce a tool arg to a finite number (JS Number + single-element arrays).
 *  Lockstep with btf_viewer_pkg/ai_tools.py ``_as_scalar_float``. */
export function asScalarNumber(value) {
  if (value == null || typeof value === 'boolean') return null
  if (typeof value === 'number') return Number.isFinite(value) ? value : null
  if (Array.isArray(value)) {
    if (value.length !== 1) return null
    return asScalarNumber(value[0])
  }
  if (typeof value === 'string') {
    const s = value.trim()
    if (!s) return null
    const n = Number(s)
    return Number.isFinite(n) ? n : null
  }
  // Match JS Number([x]) for other ToPrimitive cases only via Number()
  const n = Number(value)
  return Number.isFinite(n) ? n : null
}

/** Map confidence args to high|medium|low (empty if omitted/unknown). */
export function normalizeConfidenceBand(value) {
  let raw = String(value || '').trim().toLowerCase().replace(/[-_]/g, ' ')
  if (!raw) return ''
  if (raw === 'high' || raw === 'h') return 'high'
  if (raw === 'medium' || raw === 'med' || raw === 'm' || raw === 'mid') return 'medium'
  if (raw === 'low' || raw === 'l') return 'low'
  if (raw.includes('high')) return 'high'
  if (raw.includes('medium') || raw.includes('med')) return 'medium'
  if (raw.includes('low')) return 'low'
  return ''
}

/**
 * Coerce verify_claim / challenge_conclusion text from common model aliases.
 * Small local models often omit ``claim`` and send hypothesis/statement/etc.
 */
export function coerceClaimText(args = null) {
  const a = args && typeof args === 'object' && !Array.isArray(args) ? args : {}
  const keys = [
    'claim', 'statement', 'hypothesis', 'conclusion', 'text', 'assertion',
    'finding', 'summary', 'message', 'query', 'description',
  ]
  for (const key of keys) {
    const v = String(a[key] ?? '').trim()
    if (v) return v
  }
  const subject = String(a.subject || '').trim()
  const object = String(a.object || a.target || '').trim()
  if (subject && object) return `${subject} causes ${object}`
  if (subject) return subject
  if (object) return object
  return ''
}

function fmtTraceNum(n) {
  const v = asScalarNumber(n)
  if (v == null) return String(n ?? '')
  return Number.isInteger(v) ? String(v) : String(v)
}

export function validateToolCall(name, args) {
  const a = args && typeof args === 'object' ? args : {}
  if (name === AI_TOOL_SET_CURSORS) {
    const times = asFloatList(a.timestamps).slice(0, MAX_CURSORS_TOOL)
    if (!times.length) return { args: null, error: 'timestamps must be a non-empty number array' }
    return { args: { timestamps: times }, error: '' }
  }
  if (name === AI_TOOL_ZOOM_TO_RANGE) {
    const lo = asScalarNumber(a.start_time)
    const hi = asScalarNumber(a.end_time)
    if (lo == null || hi == null) {
      return { args: null, error: 'start_time and end_time must be numbers' }
    }
    if (hi === lo) return { args: null, error: 'start_time and end_time must differ' }
    return {
      args: { start_time: Math.min(lo, hi), end_time: Math.max(lo, hi) },
      error: '',
    }
  }
  if (name === AI_TOOL_HIGHLIGHT_TASK) {
    return { args: { task_name_or_id: String(a.task_name_or_id || '').trim() }, error: '' }
  }
  if (name === AI_TOOL_SET_VIEW_MODE) {
    const mode = String(a.mode || '').trim().toLowerCase()
    if (mode !== 'task' && mode !== 'core') {
      return { args: null, error: 'mode must be "task" or "core"' }
    }
    let ori = a.orientation
    if (ori != null && ori !== '') {
      ori = String(ori).trim().toLowerCase()
      if (ori === 'h' || ori === 'horiz') ori = 'horizontal'
      if (ori === 'v' || ori === 'vert') ori = 'vertical'
      if (ori !== 'horizontal' && ori !== 'vertical') {
        return { args: null, error: 'orientation must be "horizontal" or "vertical"' }
      }
    } else {
      ori = null
    }
    const out = { mode }
    if (ori) out.orientation = ori
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_OPEN_CORRIDOR) {
    return {
      args: {
        core_from: String(a.core_from || '').trim(),
        core_to: String(a.core_to || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_OPEN_STATS_SECTION) {
    const section = String(a.section || a.section_id || '').trim()
    if (!section) {
      return { args: null, error: 'section must be a non-empty Statistics section id or title' }
    }
    // AI often passes the header title ("Ready-Gap (Starvation)") or a loose
    // spelling; resolve to the canonical id so it actually expands.
    return { args: { section: resolveStatsSectionId(section) || section }, error: '' }
  }
  if (name === AI_TOOL_ADD_ANNOTATION) {
    const t = asScalarNumber(a.time)
    if (t == null) return { args: null, error: 'time must be a number' }
    let note = String(a.note || '').trim()
    if (!note) return { args: null, error: 'note must be a non-empty string' }
    if (note.length > MAX_ANNOTATION_NOTE) note = note.slice(0, MAX_ANNOTATION_NOTE).trimEnd()
    return { args: { time: t, note }, error: '' }
  }
  if (name === AI_TOOL_QUERY_RAW_METRIC) {
    let task = String(a.task || '').trim()
    const metric = normalizeRawMetric(a.metric)
    if (!metric) {
      return {
        args: null,
        error: `metric must be one of: ${AI_RAW_METRIC_NAMES.join(', ')}`,
      }
    }
    if (!task && metric === AI_RAW_METRIC_IRQ_LATENCY) task = '*'
    if (!task) return { args: null, error: 'task must be a non-empty string' }
    return { args: { task, metric }, error: '' }
  }
  if (name === AI_TOOL_EXPORT_REPORT) {
    let fmt = String(a.format || 'html').trim().toLowerCase()
    if (fmt === 'htm' || fmt === 'html') fmt = 'html'
    else if (fmt === 'csv') fmt = 'csv'
    else if (fmt === 'json') fmt = 'json'
    else return { args: null, error: 'format must be "html", "csv", or "json"' }
    let mode = String(a.mode || a.report_mode || 'summary').trim().toLowerCase()
    if (!['summary', 'technical', 'full'].includes(mode)) mode = 'summary'
    return { args: { format: fmt, mode }, error: '' }
  }
  if (name === AI_TOOL_CLEAR_MARKS) {
    let what = String(a.what || 'all').trim().toLowerCase()
    const aliases = {
      annotation: 'annotations', cursor: 'cursors', bookmark: 'bookmarks',
      marks: 'all', both: 'all',
    }
    what = aliases[what] || what
    if (!AI_CLEAR_MARKS_TARGETS.includes(what)) {
      return {
        args: null,
        error: `what must be one of: ${AI_CLEAR_MARKS_TARGETS.join(', ')}`,
      }
    }
    return { args: { what }, error: '' }
  }
  if (name === AI_TOOL_RESET_VIEW) return { args: {}, error: '' }
  if (name === AI_TOOL_SEARCH_TIMELINE) {
    const query = String(a.query || '').trim()
    if (!query) return { args: null, error: 'query must be a non-empty string' }
    let mode = String(a.mode || 'contains').trim().toLowerCase()
    if (mode === 'tag') mode = 'tags'
    if (!AI_FIND_MODES.includes(mode)) {
      return { args: null, error: `mode must be one of: ${AI_FIND_MODES.join(', ')}` }
    }
    return { args: { query, mode }, error: '' }
  }
  if (name === AI_TOOL_TRIGGER_COMPARE) {
    return {
      args: {
        tab_a: String(a.tab_a ?? '').trim(),
        tab_b: String(a.tab_b ?? '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_INVESTIGATE) {
    let depth = Number(a.depth ?? 2)
    if (!Number.isFinite(depth)) {
      return { args: null, error: 'depth must be an integer 1–5' }
    }
    depth = Math.max(1, Math.min(5, Math.trunc(depth)))
    return {
      args: {
        finding_id: String(a.finding_id || '').trim(),
        depth,
      },
      error: '',
    }
  }
  if (name === AI_TOOL_DETECT_ANOMALIES) {
    let limit = Number(a.limit ?? 10)
    if (!Number.isFinite(limit)) {
      return { args: null, error: 'limit must be an integer 1–40' }
    }
    return { args: { limit: Math.max(1, Math.min(40, Math.trunc(limit))) }, error: '' }
  }
  if (name === AI_TOOL_CORRELATE_EVENTS) {
    const task = String(a.task || '').trim()
    if (!task) return { args: null, error: 'task must be a non-empty string' }
    const out = { task, around_time: null, window: 0 }
    if (a.around_time != null && String(a.around_time).trim() !== '') {
      const t = asScalarNumber(a.around_time)
      if (t == null) return { args: null, error: 'around_time must be a number' }
      out.around_time = t
    }
    if (a.window != null && String(a.window).trim() !== '') {
      const w = asScalarNumber(a.window)
      if (w == null) return { args: null, error: 'window must be a number' }
      out.window = Math.max(0, w)
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_FIND_CRITICAL_PATH) {
    const task = String(a.task || '').trim()
    if (!task) return { args: null, error: 'task must be a non-empty string' }
    const out = { task, timestamp: null, window: 2000 }
    if (a.timestamp != null && String(a.timestamp).trim() !== '') {
      const t = asScalarNumber(a.timestamp)
      if (t == null) return { args: null, error: 'timestamp must be a number' }
      out.timestamp = t
    }
    if (a.window != null && String(a.window).trim() !== '') {
      const w = asScalarNumber(a.window)
      if (w == null) return { args: null, error: 'window must be a number' }
      out.window = Math.max(0, w)
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_COMPARE_PERFORMANCE) {
    return {
      args: {
        tab_a: String(a.tab_a ?? '').trim(),
        tab_b: String(a.tab_b ?? '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_GENERATE_REPORT) {
    return {
      args: {
        report_type: String(a.report_type || 'performance').trim().toLowerCase() || 'performance',
        finding_id: String(a.finding_id || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_CHECK_BUDGET) {
    if (a.budgets != null && (typeof a.budgets !== 'object' || Array.isArray(a.budgets))) {
      return { args: null, error: 'budgets must be an object' }
    }
    if (a.tasks != null && !Array.isArray(a.tasks)) {
      return { args: null, error: 'tasks must be an array' }
    }
    const out = {}
    if (a.budgets && typeof a.budgets === 'object') out.budgets = a.budgets
    if (Array.isArray(a.tasks)) {
      out.tasks = a.tasks.filter(t => t && typeof t === 'object' && !Array.isArray(t))
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_OPTIMIZE) {
    let limit = Number(a.limit ?? 5)
    if (!Number.isFinite(limit)) {
      return { args: null, error: 'limit must be an integer 1–20' }
    }
    return { args: { limit: Math.max(1, Math.min(20, Math.trunc(limit))) }, error: '' }
  }
  if (name === AI_TOOL_REGRESSION_EXPLAIN) {
    return {
      args: {
        tab_a: String(a.tab_a ?? '').trim(),
        tab_b: String(a.tab_b ?? '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_BOOKMARK_FINDING) {
    const t = asScalarNumber(a.time)
    if (t == null) return { args: null, error: 'time must be a number' }
    let kind = String(a.kind || '').trim().toLowerCase().replace(/-/g, '_').replace(/ /g, '_')
    if (['root', 'cause', 'rca'].includes(kind)) kind = 'root_cause'
    if (['corr', 'related'].includes(kind)) kind = 'correlated'
    if (['ok', 'normal', 'ref'].includes(kind)) kind = 'reference'
    if (!AI_BOOKMARK_KINDS.includes(kind)) {
      return { args: null, error: `kind must be one of: ${AI_BOOKMARK_KINDS.join(', ')}` }
    }
    let note = String(a.note || '').trim()
    if (note.length > MAX_ANNOTATION_NOTE) note = note.slice(0, MAX_ANNOTATION_NOTE).trimEnd()
    return { args: { time: t, kind, note }, error: '' }
  }
  if (name === AI_TOOL_INVESTIGATION_REPLAY) {
    const toolsRun = a.tools_run || []
    if (!Array.isArray(toolsRun)) {
      return { args: null, error: 'tools_run must be an array of strings' }
    }
    const evidence = a.evidence_times || []
    if (!Array.isArray(evidence)) {
      return { args: null, error: 'evidence_times must be an array of numbers' }
    }
    return {
      args: {
        finding_id: String(a.finding_id || '').trim(),
        conclusion: String(a.conclusion || '').trim(),
        tools_run: toolsRun.map(t => String(t)).filter(Boolean),
        evidence_times: asFloatList(evidence),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_WHAT_IF) {
    let change = String(a.change || '').trim()
    const task = String(a.task || a.task_id || a.task_name_or_id || '').trim()
    // Models often pass only a task id after "run what_if on task 9".
    if (!change && task) change = `pin ${task} to preferred core`
    if (!change) {
      return {
        args: null,
        error:
          'change must describe the experiment '
          + '(e.g. pin CS[9] to Core_0), or pass task for a default pin',
      }
    }
    return {
      args: {
        change,
        task,
      },
      error: '',
    }
  }
  if (name === AI_TOOL_OPTIMIZE_EXPERIMENT) {
    let limit = Number(a.limit ?? 5)
    if (!Number.isFinite(limit)) {
      return { args: null, error: 'limit must be an integer 1–12' }
    }
    return {
      args: {
        task: String(a.task || '').trim(),
        limit: Math.max(1, Math.min(12, Math.trunc(limit))),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_ANALYZE_TRACES) return { args: {}, error: '' }
  if (name === AI_TOOL_BASELINE_SCORE) {
    if (a.baseline != null && (typeof a.baseline !== 'object' || Array.isArray(a.baseline))) {
      return { args: null, error: 'baseline must be an object' }
    }
    if (a.snapshot != null && (typeof a.snapshot !== 'object' || Array.isArray(a.snapshot))) {
      return { args: null, error: 'snapshot must be an object' }
    }
    const out = { task: String(a.task || '').trim() }
    if (a.baseline && typeof a.baseline === 'object') out.baseline = a.baseline
    if (a.snapshot && typeof a.snapshot === 'object') out.snapshot = a.snapshot
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_RECOMMEND_EXPERIMENTS) {
    let limit = Number(a.limit ?? 5)
    if (!Number.isFinite(limit)) {
      return { args: null, error: 'limit must be an integer 1–20' }
    }
    return {
      args: {
        finding_id: String(a.finding_id || '').trim(),
        task: String(a.task || '').trim(),
        limit: Math.max(1, Math.min(20, Math.trunc(limit))),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_EXPORT_INVESTIGATION) {
    const toolsRun = a.tools_run || []
    if (!Array.isArray(toolsRun)) {
      return { args: null, error: 'tools_run must be an array of strings' }
    }
    const evidence = a.evidence_times || []
    if (!Array.isArray(evidence)) {
      return { args: null, error: 'evidence_times must be an array of numbers' }
    }
    return {
      args: {
        finding_id: String(a.finding_id || '').trim(),
        conclusion: String(a.conclusion || '').trim(),
        tools_run: toolsRun.map(t => String(t)).filter(Boolean),
        evidence_times: asFloatList(evidence),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_DETECT_PRIORITY_INVERSION) {
    const out = { task: String(a.task || '').trim(), window: null }
    if (a.window != null && String(a.window).trim() !== '') {
      const w = Number(a.window)
      if (!Number.isFinite(w)) return { args: null, error: 'window must be a number' }
      out.window = Math.max(0, w)
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_FIND_RELATED_FINDINGS) {
    let limit = Number(a.limit ?? 10)
    if (!Number.isFinite(limit)) {
      return { args: null, error: 'limit must be an integer 1–40' }
    }
    const out = {
      finding_id: String(a.finding_id || '').trim(),
      task: String(a.task || '').trim(),
      metric: String(a.metric || '').trim().toLowerCase(),
      window: null,
      limit: Math.max(1, Math.min(40, Math.trunc(limit))),
    }
    if (a.window != null && String(a.window).trim() !== '') {
      const w = Number(a.window)
      if (!Number.isFinite(w)) return { args: null, error: 'window must be a number' }
      out.window = Math.max(0, w)
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_COMPARE_TASKS) {
    const taskA = String(a.task_a || '').trim()
    const taskB = String(a.task_b || '').trim()
    if (!taskA || !taskB) {
      return { args: null, error: 'task_a and task_b must be non-empty strings' }
    }
    if (a.metrics != null && !Array.isArray(a.metrics)) {
      return { args: null, error: 'metrics must be an array' }
    }
    const out = { task_a: taskA, task_b: taskB }
    if (Array.isArray(a.metrics)) {
      out.metrics = a.metrics.map(m => String(m || '').trim().toLowerCase()).filter(Boolean)
    }
    return { args: out, error: '' }
  }
  if (name === AI_TOOL_EXPLAIN_FINDING) {
    let level = String(a.level || 'technical').trim().toLowerCase() || 'technical'
    if (!['quick', 'technical', 'deep'].includes(level)) {
      return { args: null, error: 'level must be "quick", "technical", or "deep"' }
    }
    return {
      args: {
        finding_id: String(a.finding_id || '').trim(),
        level,
      },
      error: '',
    }
  }
  if (name === AI_TOOL_INTERPRET_QUERY) {
    const q = String(a.question || '').trim()
    if (!q) return { args: null, error: 'question must be a non-empty string' }
    return { args: { question: q }, error: '' }
  }
  if (name === AI_TOOL_VALIDATE_EXPERIMENT) {
    const expected = a.expected && typeof a.expected === 'object' ? a.expected : {}
    const actual = a.actual && typeof a.actual === 'object' ? a.actual : {}
    return { args: { expected, actual }, error: '' }
  }
  if (name === AI_TOOL_MANAGE_HYPOTHESES) {
    const hid = String(a.hypothesis_id || '').trim()
    if (!hid) return { args: null, error: 'hypothesis_id must be a non-empty string' }
    const status = String(a.status || '').trim().toLowerCase()
    if (!['supported', 'possible', 'rejected', 'need_evidence'].includes(status)) {
      return { args: null, error: 'status must be supported|possible|rejected|need_evidence' }
    }
    return {
      args: {
        hypothesis_id: hid,
        status,
        reason: String(a.reason || '').trim(),
        finding_id: String(a.finding_id || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_PLAN_INVESTIGATION) {
    return {
      args: {
        question: String(a.question || '').trim(),
        finding_id: String(a.finding_id || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_SUGGEST_SCOPE) {
    return { args: { question: String(a.question || '').trim() }, error: '' }
  }
  if (name === AI_TOOL_DETECT_CONTRADICTIONS) {
    const metrics = a.metrics && typeof a.metrics === 'object' ? a.metrics : {}
    return {
      args: { hypothesis: String(a.hypothesis || '').trim(), metrics },
      error: '',
    }
  }
  if (name === AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY) {
    if (a.tools_run != null && !Array.isArray(a.tools_run)) {
      return { args: null, error: 'tools_run must be an array' }
    }
    return { args: { tools_run: (a.tools_run || []).map((t) => String(t)) }, error: '' }
  }
  if ([
    AI_TOOL_CLUSTER_FINDINGS, AI_TOOL_GENERATE_FINGERPRINT, AI_TOOL_BUILD_CAUSAL_CHAIN,
  ].includes(name)) {
    return { args: {}, error: '' }
  }
  if (name === AI_TOOL_FIND_SIMILAR_INVESTIGATIONS) {
    const limit = a.limit == null ? 5 : Number.parseInt(a.limit, 10)
    if (!Number.isFinite(limit)) return { args: null, error: 'limit must be an integer' }
    return { args: { limit }, error: '' }
  }
  if (name === AI_TOOL_REGRESSION_LOCALIZE) {
    return {
      args: {
        label_a: String(a.label_a || 'A').trim() || 'A',
        label_b: String(a.label_b || 'B').trim() || 'B',
      },
      error: '',
    }
  }
  if (name === AI_TOOL_GENERATE_EXPERIMENT_PLAN) {
    let limit = a.limit == null ? 3 : Number.parseInt(a.limit, 10)
    if (!Number.isFinite(limit)) limit = 3
    return { args: { task: String(a.task || '').trim(), limit }, error: '' }
  }
  if (name === AI_TOOL_RECORD_EXPERIMENT_OUTCOME) {
    return {
      args: {
        change: String(a.change || '').trim(),
        predicted: String(a.predicted || '').trim(),
        actual: String(a.actual || '').trim(),
        quality: String(a.quality || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_SCORE_INVESTIGATION) {
    if (a.tools_run != null && !Array.isArray(a.tools_run)) {
      return { args: null, error: 'tools_run must be an array' }
    }
    let elapsed = a.elapsed_s
    if (elapsed != null && elapsed !== '') {
      elapsed = Number(elapsed)
      if (!Number.isFinite(elapsed)) return { args: null, error: 'elapsed_s must be a number' }
    } else elapsed = null
    return {
      args: {
        tools_run: (a.tools_run || []).map((t) => String(t)),
        conclusion: String(a.conclusion || '').trim(),
        confidence: normalizeConfidenceBand(a.confidence),
        elapsed_s: elapsed,
      },
      error: '',
    }
  }
  if (name === AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY) {
    return { args: { task: String(a.task || '').trim() }, error: '' }
  }
  if (name === AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH) {
    return { args: { task: String(a.task || '').trim() }, error: '' }
  }
  if (name === AI_TOOL_DECOMPOSE_RESPONSE_TIME) {
    return { args: { task: String(a.task || '').trim() }, error: '' }
  }
  if (name === AI_TOOL_RANK_ROOT_CAUSES) return { args: {}, error: '' }
  if (name === AI_TOOL_VERIFY_CLAIM) {
    const claim = coerceClaimText(a)
    if (!claim) return { args: null, error: 'claim must be a non-empty string' }
    if (a.evidence != null && !Array.isArray(a.evidence)) {
      return { args: null, error: 'evidence must be an array' }
    }
    return {
      args: {
        claim,
        claim_type: String(a.claim_type || 'causal').trim() || 'causal',
        subject: String(a.subject || '').trim(),
        object: String(a.object || '').trim(),
        evidence: [...(a.evidence || [])],
      },
      error: '',
    }
  }
  if (name === AI_TOOL_CHALLENGE_CONCLUSION) {
    return {
      args: { conclusion: coerceClaimText(a) || String(a.conclusion || '').trim() },
      error: '',
    }
  }
  if (name === AI_TOOL_INVESTIGATION_MEMORY) {
    const rec = a.record && typeof a.record === 'object' ? a.record : null
    const limit = a.limit == null ? 5 : Number.parseInt(a.limit, 10)
    if (!Number.isFinite(limit)) return { args: null, error: 'limit must be an integer' }
    return {
      args: {
        action: String(a.action || 'recall').trim() || 'recall',
        record: rec,
        limit,
      },
      error: '',
    }
  }
  if (name === AI_TOOL_CLUSTER_INCIDENTS) {
    const win = a.window_ns == null ? 1e6 : Number(a.window_ns)
    if (!Number.isFinite(win)) return { args: null, error: 'window_ns must be a number' }
    return { args: { window_ns: win }, error: '' }
  }
  if (name === AI_TOOL_CLOSE_INVESTIGATION) {
    return {
      args: {
        conclusion: String(a.conclusion || '').trim(),
        confidence: normalizeConfidenceBand(a.confidence),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_ANALYZE_DISTRIBUTION) {
    if (a.values != null && !Array.isArray(a.values)) {
      return { args: null, error: 'values must be an array' }
    }
    const metric = String(a.metric || '').trim()
    if (metric && !normalizeDistributionMetric(metric, String(a.task || ''))) {
      return {
        args: null,
        error: 'analyze_distribution does not support interrupt latency; use query_raw_metric with interrupt_latency, or blocking for off-CPU wait',
      }
    }
    return {
      args: {
        values: [...(a.values || [])],
        metric,
        task: String(a.task || '').trim(),
      },
      error: '',
    }
  }
  if (name === AI_TOOL_ANALYZE_PERIODICITY) {
    if (a.times != null && !Array.isArray(a.times)) {
      return { args: null, error: 'times must be an array' }
    }
    if (a.durations != null && !Array.isArray(a.durations)) {
      return { args: null, error: 'durations must be an array' }
    }
    let expected = a.expected
    if (expected != null && expected !== '') {
      expected = Number(expected)
      if (!Number.isFinite(expected)) return { args: null, error: 'expected must be a number' }
    } else expected = null
    const src = String(a.source || 'auto').trim().toLowerCase() || 'auto'
    if (!['auto', 'tick', 'sti', 'isr', 'timer', 'release'].includes(src)) {
      return { args: null, error: 'source must be auto|tick|sti|isr|timer|release' }
    }
    return {
      args: {
        times: [...(a.times || [])],
        expected,
        source: src,
        task: String(a.task || '').trim(),
        durations: [...(a.durations || [])],
      },
      error: '',
    }
  }
  if (name === AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT) {
    if (a.tools_run != null && !Array.isArray(a.tools_run)) {
      return { args: null, error: 'tools_run must be an array' }
    }
    return {
      args: {
        conclusion: String(a.conclusion || '').trim(),
        tools_run: (a.tools_run || []).map((t) => String(t)),
      },
      error: '',
    }
  }
  return { args: null, error: `unknown tool ${JSON.stringify(name)}` }
}

// Fixed labels — same text as desktop ai_tools.summarise_tool_call.
const TOOL_FIXED_LABELS = {
  analyze_distribution: 'Analyze distribution',
  analyze_periodicity: 'Analyze periodicity',
  analyze_temporal_causality: 'Analyze temporal causality',
  assess_evidence_sufficiency: 'Assess evidence sufficiency',
  build_causal_chain: 'Build causal chain',
  build_task_dependency_graph: 'Build task dependency graph',
  challenge_conclusion: 'Challenge conclusion',
  close_investigation: 'Close investigation',
  cluster_findings: 'Cluster findings',
  cluster_incidents: 'Cluster incidents',
  decompose_response_time: 'Decompose response time',
  detect_contradictions: 'Detect contradictions',
  find_similar_investigations: 'Find similar investigations',
  generate_experiment_plan: 'Generate experiment plan',
  generate_fingerprint: 'Generate trace fingerprint',
  investigation_memory: 'Investigation memory',
  plan_investigation: 'Plan investigation',
  rank_root_causes: 'Rank root causes',
  record_experiment_outcome: 'Record experiment outcome',
  regression_localize: 'Localize regression',
  score_investigation: 'Score investigation',
  suggest_scope: 'Suggest investigation scope',
  summarize_investigation_context: 'Summarize investigation context',
  verify_claim: 'Verify claim',
}

export function summariseToolCall(name, args) {
  const a = args && typeof args === 'object' ? args : {}
  if (name === AI_TOOL_SET_CURSORS) {
    const times = asFloatList(a.timestamps)
    if (!times.length) return 'Set cursors'
    return `Set cursors at [${times.slice(0, MAX_CURSORS_TOOL).map(fmtTraceNum).join(', ')}]`
  }
  if (name === AI_TOOL_ZOOM_TO_RANGE) {
    const lo = Number(a.start_time)
    const hi = Number(a.end_time)
    if (Number.isFinite(lo) && Number.isFinite(hi)) {
      return `Zoom to range ${fmtTraceNum(lo)}–${fmtTraceNum(hi)}`
    }
    return 'Zoom to range'
  }
  if (name === AI_TOOL_HIGHLIGHT_TASK) {
    const key = String(a.task_name_or_id || '').trim()
    return key ? `Highlight task ${key}` : 'Clear task highlight'
  }
  if (name === AI_TOOL_SET_VIEW_MODE) {
    let label = `Set view mode ${String(a.mode || '?').trim()}`
    if (a.orientation) label += `, ${a.orientation}`
    return label
  }
  if (name === AI_TOOL_OPEN_CORRIDOR) {
    const src = String(a.core_from || '').trim()
    const dst = String(a.core_to || '').trim()
    if (src && dst) return `Open corridor inspector ${src} → ${dst}`
    return 'Open corridor inspector'
  }
  if (name === AI_TOOL_OPEN_STATS_SECTION) {
    const sec = String(a.section || a.section_id || '').trim() || 'section'
    const sid = resolveStatsSectionId(sec)
    return `Open Statistics: ${sid ? statsSectionTitle(sid) : sec}`
  }
  if (name === AI_TOOL_ADD_ANNOTATION) {
    const note = String(a.note || '').trim() || 'annotation'
    const t = Number(a.time)
    if (Number.isFinite(t)) return `Add annotation at ${fmtTraceNum(t)}: ${note}`
    return `Add annotation: ${note}`
  }
  if (name === AI_TOOL_QUERY_RAW_METRIC) {
    const task = String(a.task || '').trim() || '?'
    const metric = normalizeRawMetric(a.metric) || String(a.metric || '?')
    return `Query ${metric} for ${task}`
  }
  if (name === AI_TOOL_EXPORT_REPORT) {
    const fmt = String(a.format || 'html').trim().toLowerCase() || 'html'
    return `Export ${fmt} report`
  }
  if (name === AI_TOOL_CLEAR_MARKS) {
    return `Clear marks (${String(a.what || 'all').trim() || 'all'})`
  }
  if (name === AI_TOOL_RESET_VIEW) return 'Reset view'
  if (name === AI_TOOL_SEARCH_TIMELINE) {
    const q = String(a.query || '').trim()
    const mode = String(a.mode || 'contains').trim() || 'contains'
    const shown = q.length <= 40 ? q : `${q.slice(0, 37)}…`
    return `Search timeline [${mode}] ${JSON.stringify(shown)}`
  }
  if (name === AI_TOOL_TRIGGER_COMPARE) {
    const aTab = String(a.tab_a || '0').trim() || '0'
    const bTab = String(a.tab_b || '1').trim() || '1'
    return `Compare tabs ${aTab} vs ${bTab}`
  }
  if (name === AI_TOOL_INVESTIGATE) {
    const fid = String(a.finding_id || '').trim() || 'top finding'
    return `Investigate ${fid} (depth ${a.depth ?? 2})`
  }
  if (name === AI_TOOL_DETECT_ANOMALIES) {
    return `Detect anomalies (limit ${a.limit ?? 10})`
  }
  if (name === AI_TOOL_CORRELATE_EVENTS) {
    return `Correlate events for ${String(a.task || '?').trim() || '?'}`
  }
  if (name === AI_TOOL_FIND_CRITICAL_PATH) {
    const task = String(a.task || '?').trim() || '?'
    const ts = a.timestamp
    if (ts != null && Number.isFinite(Number(ts))) {
      const n = Number(ts)
      const label = Number.isInteger(n) ? String(Math.trunc(n)) : String(n)
      return `Find critical path for ${task} @ ${label}`
    }
    return `Find critical path for ${task}`
  }
  if (name === AI_TOOL_COMPARE_PERFORMANCE) {
    return 'Compare performance (A vs B)'
  }
  if (name === AI_TOOL_GENERATE_REPORT) {
    return `Generate ${String(a.report_type || 'performance')} report`
  }
  if (name === AI_TOOL_CHECK_BUDGET) {
    const n = Array.isArray(a.tasks) ? a.tasks.length : 0
    return n ? `Check budget (${n} task row(s))` : 'Check budget'
  }
  if (name === AI_TOOL_OPTIMIZE) {
    return `Optimize (limit ${a.limit ?? 5})`
  }
  if (name === AI_TOOL_REGRESSION_EXPLAIN) {
    return 'Explain regression (A vs B)'
  }
  if (name === AI_TOOL_BOOKMARK_FINDING) {
    const kind = String(a.kind || 'evidence').trim() || 'evidence'
    const t = Number(a.time)
    if (Number.isFinite(t)) return `Bookmark ${kind} at ${fmtTraceNum(t)}`
    return `Bookmark ${kind}`
  }
  if (name === AI_TOOL_INVESTIGATION_REPLAY) {
    const fid = String(a.finding_id || '').trim() || 'top finding'
    return `Investigation replay (${fid})`
  }
  if (name === AI_TOOL_WHAT_IF) {
    const change = String(a.change || '').trim()
    const shown = change.length <= 40 ? change : `${change.slice(0, 37)}…`
    return shown ? `What-if: ${shown}` : 'What-if'
  }
  if (name === AI_TOOL_OPTIMIZE_EXPERIMENT) {
    const task = String(a.task || '').trim()
    return `Optimize experiment (${task || 'auto'}, limit ${a.limit ?? 5})`
  }
  if (name === AI_TOOL_ANALYZE_TRACES) return 'Analyze loaded traces'
  if (name === AI_TOOL_BASELINE_SCORE) {
    const task = String(a.task || '').trim()
    return `Baseline score (${task || 'all tasks'})`
  }
  if (name === AI_TOOL_RECOMMEND_EXPERIMENTS) {
    const fid = String(a.finding_id || '').trim()
    const task = String(a.task || '').trim()
    const label = fid || task || 'top finding'
    return `Recommend experiments (${label})`
  }
  if (name === AI_TOOL_EXPORT_INVESTIGATION) return 'Export investigation (JSON)'
  if (name === AI_TOOL_DETECT_PRIORITY_INVERSION) {
    const task = String(a.task || '').trim()
    return `Detect priority inversion (${task || 'all tasks'})`
  }
  if (name === AI_TOOL_FIND_RELATED_FINDINGS) {
    const fid = String(a.finding_id || '').trim()
    const task = String(a.task || '').trim()
    const metric = String(a.metric || '').trim()
    const label = fid || task || metric || 'top finding'
    return `Find related findings (${label})`
  }
  if (name === AI_TOOL_COMPARE_TASKS) {
    const aTask = String(a.task_a || '?').trim() || '?'
    const bTask = String(a.task_b || '?').trim() || '?'
    return `Compare tasks ${aTask} vs ${bTask}`
  }
  if (name === AI_TOOL_EXPLAIN_FINDING) {
    const fid = String(a.finding_id || '').trim() || 'top finding'
    const level = String(a.level || 'technical').trim() || 'technical'
    return `Explain finding ${fid} (${level})`
  }
  if (name === AI_TOOL_INTERPRET_QUERY) {
    const q = String(a.question || '').trim()
    const shown = q.length <= 40 ? q : `${q.slice(0, 37)}…`
    return shown ? `Interpret query ${JSON.stringify(shown)}` : 'Interpret query'
  }
  if (name === AI_TOOL_VALIDATE_EXPERIMENT) return 'Validate experiment (expected vs actual)'
  if (name === AI_TOOL_MANAGE_HYPOTHESES) {
    const hid = String(a.hypothesis_id || '').trim() || 'hypothesis'
    const st = String(a.status || '').trim() || 'status'
    return `Hypothesis ${hid} → ${st}`
  }
  if (Object.prototype.hasOwnProperty.call(TOOL_FIXED_LABELS, name)) return TOOL_FIXED_LABELS[name]
  return String(name || '').replace(/_/g, ' ')
}

export function parseAiAutoApply(value) {
  if (value === true) return true
  if (value === false || value == null) return false
  return ['1', 'true', 'yes', 'on'].includes(String(value).trim().toLowerCase())
}

function taskMatchAliases(raw) {
  const text = String(raw || '').trim()
  if (!text) return []
  const aliases = [text]
  if (text.charCodeAt(0) === 0) {
    const sep = text.indexOf('\x00', 1)
    if (sep > 0) {
      const tid = text.slice(1, sep)
      const name = text.slice(sep + 1)
      if (name && name !== 'TICK') aliases.push(`${name}[${tid}]`, name, tid)
      else if (name) aliases.push(name)
    }
    return aliases.filter(Boolean)
  }
  const m = /\[(\d+)\]\s*$/.exec(text)
  if (m) {
    aliases.push(m[1])
    const prefix = text.slice(0, m.index).trim()
    if (prefix) aliases.push(prefix)
  }
  if (/^\d+$/.test(text)) aliases.push(`[${text}]`)
  return aliases.filter(Boolean)
}

const CORE_NUM_RE = /^(?:core[\s_-]*)?(\d+)$/i
const CORE_SHORT_RE = /^c(\d+)$/i

function coreMatchAliases(raw) {
  const text = String(raw || '').trim()
  if (!text) return []
  const aliases = [text]
  const compact = text.replace(/[\s_-]+/g, '_')
  if (!aliases.includes(compact)) aliases.push(compact)
  const spaced = text.replace(/_/g, ' ')
  if (!aliases.includes(spaced)) aliases.push(spaced)
  const m = CORE_NUM_RE.exec(text) || CORE_SHORT_RE.exec(text)
  if (m) {
    const n = String(Number(m[1]))
    aliases.push(n, `Core_${n}`, `core_${n}`, `Core ${n}`, `c${n}`, `C${n}`)
  }
  return [...new Set(aliases.filter(Boolean))]
}

export function resolveCoreKey(coreNameOrId, candidates) {
  const want = String(coreNameOrId || '').trim()
  if (!want) return null
  const names = (candidates || []).map(c => String(c || '')).filter(Boolean)
  if (!names.length) return null
  if (names.includes(want)) return want
  const lower = new Map(names.map(n => [n.toLowerCase(), n]))
  if (lower.has(want.toLowerCase())) return lower.get(want.toLowerCase())
  const byAlias = new Map()
  for (const name of names) {
    for (const alias of coreMatchAliases(name)) {
      const key = alias.toLowerCase()
      const list = byAlias.get(key) || []
      if (!list.includes(name)) list.push(name)
      byAlias.set(key, list)
    }
  }
  const hits = []
  for (const alias of coreMatchAliases(want)) {
    for (const orig of byAlias.get(alias.toLowerCase()) || []) {
      if (!hits.includes(orig)) hits.push(orig)
    }
  }
  return hits.length ? hits[0] : null
}

export function normalizeTaskLookupQuery(taskNameOrId) {
  let text = String(taskNameOrId || '').trim()
  if (!text) return ''
  text = text.replace(/\s*\((?:core\s*)?\d+\)\s*$/i, '').trim() || text
  const m = /([A-Za-z_][\w]*\[\d+\])/.exec(text)
  return m ? m[1] : text
}

export function resolveTaskKey(taskNameOrId, candidates) {
  const raw = String(taskNameOrId || '').trim()
  if (!raw) return null
  const names = (candidates || []).map(c => String(c || '')).filter(Boolean)
  if (!names.length) return null
  const queries = [raw]
  const norm = normalizeTaskLookupQuery(raw)
  if (norm && !queries.includes(norm)) queries.push(norm)

  const lower = new Map(names.map(n => [n.toLowerCase(), n]))
  const byAlias = new Map()
  for (const name of names) {
    for (const alias of taskMatchAliases(name)) {
      const key = alias.toLowerCase()
      const list = byAlias.get(key) || []
      if (!list.includes(name)) list.push(name)
      byAlias.set(key, list)
    }
  }
  // A trace lists a task under several spellings (merge key, display name).
  const onlyTask = hits => (new Set(hits.map(taskMergeKey)).size === 1
    ? hits.find(h => !h.startsWith('\x00')) ?? hits[0]
    : null)
  for (const want of queries) {
    if (names.includes(want)) return want
    if (lower.has(want.toLowerCase())) return lower.get(want.toLowerCase())
    const hits = byAlias.get(want.toLowerCase()) || []
    const only = onlyTask(hits)
    if (only) return only
    if (hits.length && /^\d+$/.test(want)) return hits[0]
    // An id or a core, not a part of some task's name.
    if (CORE_NUM_RE.test(want) || CORE_SHORT_RE.test(want)) continue
    const wantL = want.toLowerCase()
    const prefix = []
    const contains = []
    for (const [alias, origs] of byAlias) {
      if (alias.startsWith(wantL)) prefix.push(...origs)
      if (alias.includes(wantL)) contains.push(...origs)
    }
    const part = onlyTask(prefix) ?? onlyTask(contains)
    if (part) return part
  }
  return null
}

export function normalizeRawMetric(name) {
  const want = String(name || '').trim().toLowerCase().replace(/[-\s]/g, '_')
  return RAW_METRIC_ALIASES[want] || ''
}

export function isQueryTool(name) {
  return [
    AI_TOOL_QUERY_RAW_METRIC,
    AI_TOOL_SEARCH_TIMELINE,
    AI_TOOL_TRIGGER_COMPARE,
    AI_TOOL_INVESTIGATE,
    AI_TOOL_DETECT_ANOMALIES,
    AI_TOOL_CORRELATE_EVENTS,
    AI_TOOL_FIND_CRITICAL_PATH,
    AI_TOOL_COMPARE_PERFORMANCE,
    AI_TOOL_GENERATE_REPORT,
    AI_TOOL_CHECK_BUDGET,
    AI_TOOL_OPTIMIZE,
    AI_TOOL_REGRESSION_EXPLAIN,
    AI_TOOL_WHAT_IF,
    AI_TOOL_OPTIMIZE_EXPERIMENT,
    AI_TOOL_ANALYZE_TRACES,
    AI_TOOL_BASELINE_SCORE,
    AI_TOOL_RECOMMEND_EXPERIMENTS,
    AI_TOOL_DETECT_PRIORITY_INVERSION,
    AI_TOOL_FIND_RELATED_FINDINGS,
    AI_TOOL_COMPARE_TASKS,
    AI_TOOL_EXPLAIN_FINDING,
    AI_TOOL_INTERPRET_QUERY,
    AI_TOOL_VALIDATE_EXPERIMENT,
    AI_TOOL_MANAGE_HYPOTHESES,
    AI_TOOL_PLAN_INVESTIGATION,
    AI_TOOL_SUGGEST_SCOPE,
    AI_TOOL_DETECT_CONTRADICTIONS,
    AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY,
    AI_TOOL_CLUSTER_FINDINGS,
    AI_TOOL_GENERATE_FINGERPRINT,
    AI_TOOL_FIND_SIMILAR_INVESTIGATIONS,
    AI_TOOL_REGRESSION_LOCALIZE,
    AI_TOOL_BUILD_CAUSAL_CHAIN,
    AI_TOOL_GENERATE_EXPERIMENT_PLAN,
    AI_TOOL_RECORD_EXPERIMENT_OUTCOME,
    AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY,
    AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH,
    AI_TOOL_DECOMPOSE_RESPONSE_TIME,
    AI_TOOL_RANK_ROOT_CAUSES,
    AI_TOOL_VERIFY_CLAIM,
    AI_TOOL_CHALLENGE_CONCLUSION,
    AI_TOOL_INVESTIGATION_MEMORY,
    AI_TOOL_CLUSTER_INCIDENTS,
    AI_TOOL_CLOSE_INVESTIGATION,
    AI_TOOL_ANALYZE_DISTRIBUTION,
    AI_TOOL_ANALYZE_PERIODICITY,
    AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT,
  ].includes(String(name || ''))
}

export function isExportTool(name) {
  return String(name || '') === AI_TOOL_EXPORT_REPORT || String(name || '') === AI_TOOL_EXPORT_INVESTIGATION
}

export function toolMutatesGui(name) {
  return [
    AI_TOOL_SET_CURSORS,
    AI_TOOL_ZOOM_TO_RANGE,
    AI_TOOL_HIGHLIGHT_TASK,
    AI_TOOL_SET_VIEW_MODE,
    AI_TOOL_OPEN_CORRIDOR,
    AI_TOOL_OPEN_STATS_SECTION,
    AI_TOOL_ADD_ANNOTATION,
    AI_TOOL_BOOKMARK_FINDING,
    AI_TOOL_CLEAR_MARKS,
    AI_TOOL_RESET_VIEW,
  ].includes(String(name || ''))
}

/** True for focus/zoom/highlight tools (navigation-only). */
export function isNavigationTool(name) {
  return [
    AI_TOOL_SET_CURSORS,
    AI_TOOL_ZOOM_TO_RANGE,
    AI_TOOL_HIGHLIGHT_TASK,
  ].includes(String(name || ''))
}

/** Apply-card action classes. Keep labels stable for Desktop/Web lockstep. */
export const VIEWER_TOOL_ACTION_NAVIGATION = 'Navigation'
export const VIEWER_TOOL_ACTION_SCOPE = 'Scope'
export const VIEWER_TOOL_ACTION_FILTER = 'Filter'
export const VIEWER_TOOL_ACTION_ANNOTATION = 'Annotation'
export const VIEWER_TOOL_ACTION_EXPORT = 'Export'
export const VIEWER_TOOL_ACTION_CALCULATION = 'Calculation'

export const VIEWER_TOOL_ACTION_CLASSES = [
  VIEWER_TOOL_ACTION_NAVIGATION,
  VIEWER_TOOL_ACTION_SCOPE,
  VIEWER_TOOL_ACTION_FILTER,
  VIEWER_TOOL_ACTION_ANNOTATION,
  VIEWER_TOOL_ACTION_EXPORT,
  VIEWER_TOOL_ACTION_CALCULATION,
]

/** Classify a tool for Apply-card labels. */
export function classifyViewerTool(name) {
  const n = String(name || '')
  if (
    isNavigationTool(n)
    || [
      AI_TOOL_SET_VIEW_MODE,
      AI_TOOL_OPEN_CORRIDOR,
      AI_TOOL_OPEN_STATS_SECTION,
      AI_TOOL_RESET_VIEW,
      AI_TOOL_SEARCH_TIMELINE,
      AI_TOOL_TRIGGER_COMPARE,
    ].includes(n)
  ) {
    return VIEWER_TOOL_ACTION_NAVIGATION
  }
  if (n === AI_TOOL_SUGGEST_SCOPE) return VIEWER_TOOL_ACTION_SCOPE
  if ([
    AI_TOOL_ADD_ANNOTATION,
    AI_TOOL_BOOKMARK_FINDING,
    AI_TOOL_CLEAR_MARKS,
  ].includes(n)) {
    return VIEWER_TOOL_ACTION_ANNOTATION
  }
  if (isExportTool(n)) return VIEWER_TOOL_ACTION_EXPORT
  return VIEWER_TOOL_ACTION_CALCULATION
}

/** `[Navigation] Set cursors at […]` for Apply cards and history. */
export function formatToolActionLabel(name, args) {
  return `[${classifyViewerTool(name)}] ${summariseToolCall(name, args)}`
}

export function toolBatchAutoRuns(tools) {
  const names = (tools || []).map(t => String(t?.name || ''))
  return names.length > 0 && names.every(
    n => isQueryTool(n) || isExportTool(n) || isNavigationTool(n),
  )
}

function csvEscape(value) {
  const s = value == null ? '' : csvGuard(String(value))
  if (/[",\n\r]/.test(s)) return `"${s.replace(/"/g, '""')}"`
  return s
}

export function buildAiReportCsv({
  meta = {}, gui = {}, findings = '', annotations = [], conversation = '',
} = {}) {
  const rows = [['section', 'key', 'value']]
  for (const [k, v] of Object.entries(meta || {})) rows.push(['meta', k, v])
  const guiD = { ...(gui || {}) }
  const cursors = guiD.cursors
  delete guiD.cursors
  delete guiD.annotations
  if (cursors != null) {
    rows.push(['gui', 'cursors', Array.isArray(cursors) ? cursors.join(';') : String(cursors)])
  }
  for (const [k, v] of Object.entries(guiD)) rows.push(['gui', k, v])
  let anns = Array.isArray(annotations) ? annotations : []
  if (!anns.length && Array.isArray(gui?.annotations)) anns = gui.annotations
  for (const ann of anns) {
    if (!ann || typeof ann !== 'object') continue
    rows.push(['annotation', ann.time ?? '', ann.note ?? ''])
  }
  String(findings || '').split('\n').forEach((line, i) => {
    if (line.trim()) rows.push(['finding', String(i + 1), line])
  })
  String(conversation || '').split('\n').forEach((line, i) => {
    rows.push(['conversation', String(i + 1), line])
  })
  return `${rows.map(r => r.map(csvEscape).join(',')).join('\n')}\n`
}

function htmlEscape(text) {
  return String(text ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}


const TASK_FINDING_RE = /\b([A-Za-z][A-Za-z0-9_.-]*\[\d+\])/
// "1. [WARNING] id=blocking Title": how the findings text starts a finding.
const FINDING_TITLE_RE = /^\d+\. \[([A-Za-z]+)\](?: id=\S+)? ?(.*)/
const REPORT_SEVERITY = {
  CRITICAL: 'High', ERROR: 'High', HIGH: 'High',
  WARNING: 'Medium', WARN: 'Medium', MEDIUM: 'Medium',
}

export function filterEntriesForAiReport(entries = []) {
  const out = []
  for (const entry of entries || []) {
    let tools = []
    if (entry && typeof entry === 'object' && !Array.isArray(entry)) {
      tools = [...(entry.tools || [])]
    }
    let text = ''
    let role = ''
    if (entry && typeof entry === 'object' && !Array.isArray(entry)) {
      text = String(entry.text || entry.content || '')
      role = String(entry.role || '')
    } else if (Array.isArray(entry) && entry.length >= 2) {
      role = String(entry[0] || '')
      text = String(entry[1] || '')
    }
    // Tools-only assistant bubble (no prose) — omit entirely.
    if (tools.length && !text.trim() && role !== 'evidence') continue
    const low = text.toLowerCase()
    if (
      (low.includes('export html report') || low.includes('export_report'))
      && low.includes('pending')
      && text.trim().length < 80
    ) {
      continue
    }
    let next = entry
    if (entry && typeof entry === 'object' && !Array.isArray(entry) && 'tools' in entry) {
      next = { ...entry }
      delete next.tools
    }
    out.push(next)
  }
  return out
}

function cursorBoundsFromGui(gui = {}) {
  const cursors = gui?.cursors
  if (!Array.isArray(cursors) || cursors.length < 2) return [null, null]
  const vals = cursors.map(Number).filter(Number.isFinite)
  if (vals.length < 2) return [null, null]
  return [Math.min(...vals), Math.max(...vals)]
}

function fmtReportTime(t) {
  const v = Number(t)
  if (!Number.isFinite(v)) return String(t ?? '')
  if (Math.abs(v) >= 1000) return String(Math.round(v))
  return String(v)
}

function evidenceInScope(ev, lo, hi) {
  if (lo == null || hi == null) return true
  if (ev.start != null && ev.stop != null) {
    // A point: the cursors themselves are in scope.
    if (Number(ev.start) === Number(ev.stop)) return inTimeRange(ev.start, lo, hi)
    return overlapsRange(ev.start, ev.stop, lo, hi)
  }
  if (ev.time != null) return inTimeRange(ev.time, lo, hi)
  return true
}

function partitionReportEvidence(evidence, lo, hi) {
  const kept = []
  const rejected = []
  for (const ev of evidence || []) {
    if (!ev || typeof ev !== 'object') continue
    ;(evidenceInScope(ev, lo, hi) ? kept : rejected).push(ev)
  }
  return [kept, rejected]
}

function statusLabelForReport(key) {
  return ({
    confirmed: 'Confirmed',
    correlated: 'Correlated',
    suspected: 'Suspected',
    not_observed: 'Not observed',
    insufficient: 'Insufficient data',
  })[String(key || '')] || 'Suspected'
}

/** The findings in the findings text, most severe first. A finding is its
 * numbered title and the indented lines under it. Headings are not findings,
 * and the evidence lines only hold raw times. */
function rankedFindingsFromText(findings) {
  const rows = []
  let inFinding = false
  for (const line of String(findings || '').split('\n')) {
    const m = FINDING_TITLE_RE.exec(line)
    if (m) {
      inFinding = true
      rows.push({
        severity: REPORT_SEVERITY[m[1].toUpperCase()] || 'Info',
        finding: m[2].trim(),
        task: '—',
        scope: 'Current scope',
        confidence: 'Suspected',
      })
    } else if (!/^\s/.test(line)) {
      inFinding = false
    } else if (inFinding) {
      const text = line.trim()
      if (text && !text.startsWith('evidence:')) rows[rows.length - 1].finding += ` — ${text}`
    }
  }
  for (const row of rows) row.task = TASK_FINDING_RE.exec(row.finding)?.[1] || '—'
  const order = ['High', 'Medium', 'Info']
  return rows.sort((a, b) => order.indexOf(a.severity) - order.indexOf(b.severity))
}

function htmlTable(headers, rows) {
  const head = headers.map(h => `<th>${htmlEscape(h)}</th>`).join('')
  const body = rows.map(row => `<tr>${row.map(c => `<td>${htmlEscape(c)}</td>`).join('')}</tr>`).join('')
  return `<table class="ai-md-table"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>`
}

function detailsBlock(title, innerHtml, open = false) {
  return `<details class="report-appendix"${open ? ' open' : ''}>`
    + `<summary>${htmlEscape(title)}</summary>`
    + `<div class="appendix-body">${innerHtml}</div></details>`
}

export function buildAiReportHtml({
  meta = {}, gui = {}, findings = '', annotations = [], conversationHtml = '',
  evidencePayload = null, analysisComplete = true, reportMode = 'summary',
} = {}) {
  const stamp = (() => {
    const d = new Date()
    const p = n => String(n).padStart(2, '0')
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
      + ` ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`
  })()
  let mode = String(reportMode || 'summary').trim().toLowerCase()
  if (!['summary', 'technical', 'full'].includes(mode)) mode = 'summary'
  const metaD = { ...(meta || {}) }
  const guiD = { ...(gui || {}) }
  const payload = evidencePayload && typeof evidencePayload === 'object' ? evidencePayload : {}
  const [lo, hi] = cursorBoundsFromGui(guiD)
  let ranked = rankedFindingsFromText(findings)
  const statusKey = Object.keys(payload).length
    ? conclusionStatusFromPayload(payload)
    : (ranked.length ? 'suspected' : 'insufficient')
  const statusLabel = statusLabelForReport(statusKey)
  const completeness = analysisComplete ? 'Complete' : 'Analysis incomplete'
  const overall = ['suspected', 'insufficient'].includes(statusKey) ? 'Warning'
    : (['confirmed', 'correlated', 'not_observed'].includes(statusKey) ? 'OK' : 'Warning')

  const conclusion = String(payload.conclusion || '').trim()
  const subtitleBits = [
    `Scope: ${htmlEscape(metaD.scope || 'full trace')}`,
    `Span: ${htmlEscape(metaD.span || '—')}`,
    `Cores: ${htmlEscape(metaD.cores || '—')}`,
    `Analysis: ${htmlEscape(completeness)}`,
  ]
  if (lo != null && hi != null) {
    subtitleBits.unshift(`Cursor: ${htmlEscape(fmtReportTime(lo))}–${htmlEscape(fmtReportTime(hi))}`)
  }
  const execLines = [
    `<p class="status-row"><span class="badge">${htmlEscape(overall)}</span> `
    + `<span class="badge badge-status">${htmlEscape(statusLabel)}</span> `
    + `<span class="badge badge-${analysisComplete ? 'ok' : 'warn'}">${htmlEscape(completeness)}</span></p>`,
    `<p class="report-scope">${subtitleBits.join(' · ')}</p>`,
  ]
  if (!analysisComplete) {
    execLines.push(
      '<p class="warn-banner"><strong>Analysis incomplete.</strong> '
      + 'Export again after the investigation finishes for a consistent snapshot.</p>',
    )
  }
  execLines.push(`<p>${htmlEscape(conclusion || ranked[0]?.finding || 'No consolidated finding yet.')}</p>`)

  const covRows = []
  const checks = (payload.checks || []).filter(c => c && typeof c === 'object')
  const quality = payload.evidence_quality && typeof payload.evidence_quality === 'object'
    ? payload.evidence_quality : {}
  const qflags = quality.flags && typeof quality.flags === 'object' ? quality.flags : {}
  if (checks.length) {
    for (const c of checks.slice(0, 12)) {
      covRows.push([
        String(c.label || c.metric || 'check'),
        String(c.status || 'Not evaluated'),
        String(c.detail || '—').slice(0, 120),
      ])
    }
  } else if (Object.keys(qflags).length) {
    for (const [key, title] of [
      ['direct_evidence', 'Direct evidence'],
      ['timeline_correlation', 'Timeline correlation'],
      ['metric_correlation', 'Metric correlation'],
    ]) {
      const val = qflags[key]
      const cell = val === true ? 'Observed' : val === false ? 'Not observed'
        : (val == null ? 'Not evaluated' : String(val))
      covRows.push([title, cell, '—'])
    }
  }
  const coverageHtml = covRows.length
    ? htmlTable(['Category', 'Result', 'Strongest evidence'], covRows)
    : '<p>No coverage checklist recorded for this session.</p>'

  if (!ranked.length && conclusion) {
    ranked = [{
      severity: 'Medium', finding: conclusion.slice(0, 160), task: '—',
      scope: 'Current scope', confidence: statusLabel,
    }]
  }
  const rankedHtml = ranked.length
    ? htmlTable(
      ['Severity', 'Finding', 'Task', 'Scope', 'Confidence'],
      ranked.map(r => [r.severity, r.finding, r.task, r.scope, r.confidence]),
    )
    : '<p>No ranked findings.</p>'

  const evidence = (payload.evidence || []).filter(e => e && typeof e === 'object')
  const [kept, rejected] = partitionReportEvidence(evidence, lo, hi)
  const evRows = []
  const timeUnit = String(payload.trace_time_unit || '')
  for (const ev of kept.slice(0, 40)) {
    const label = String(ev.label || 'event')
    const taskM = TASK_FINDING_RE.exec(label)
    const task = String(ev.task || (taskM ? taskM[1] : '—'))
    let core = String(ev.core || '').trim()
    if (!core) {
      const coreM = /\b(?:Core[_\s-]?(\d+)|C(\d+))\b/i.exec(label)
      core = coreM ? `Core ${coreM[1] || coreM[2]}` : '—'
    }
    const t = ev.time ?? ev.start ?? ''
    const dur = evidenceDuration(ev, label, timeUnit) || '—'
    evRows.push([fmtReportTime(t), label, task, core || '—', dur, 'In scope'])
  }
  const evidenceHtml = evRows.length
    ? htmlTable(['Time', 'Event', 'Task', 'Core', 'Duration', 'Scope'], evRows)
    : '<p>No in-scope evidence rows.</p>'
  const rejectedRows = rejected.slice(0, 40).map(ev => [
    fmtReportTime(ev.time ?? ev.start ?? ''), String(ev.label || 'event'), 'Excluded',
  ])
  const rejectedHtml = rejectedRows.length
    ? htmlTable(['Time', 'Event', 'Scope'], rejectedRows)
    : '<p>None.</p>'

  const falsify = payload.falsify && typeof payload.falsify === 'object' ? payload.falsify : {}
  const nxt = String(falsify.next_check || '').trim()
  const nextHtml = nxt ? `<p>${htmlEscape(nxt)}</p>` : '<p>No next action recorded.</p>'
  const chain = String(payload.evidence_chain || '').trim()
  let detailHtml = '<p>See ranked findings and evidence table.</p>'
  if (conclusion || chain) {
    detailHtml = (
      `<p><strong>Observation</strong> — ${htmlEscape(conclusion || 'See evidence table.')}</p>`
      + `<p><strong>Interpretation</strong> — ${htmlEscape(chain || 'Cause not confirmed from direct events alone.')}</p>`
      + `<p><strong>Confidence</strong> — ${htmlEscape(statusLabel)} `
      + '(derived from evidence status; not a free-form model claim).</p>'
    )
  }

  const metaRows = Object.entries(metaD).map(
    ([k, v]) => `<tr><th>${htmlEscape(k)}</th><td>${htmlEscape(v)}</td></tr>`,
  ).join('')
  let anns = Array.isArray(annotations) ? annotations : []
  if (!anns.length && Array.isArray(guiD.annotations)) anns = guiD.annotations
  delete guiD.annotations
  const guiRows = Object.entries(guiD).map(([k, v]) => {
    let val = v
    if (k === 'cursors' && Array.isArray(v)) {
      val = v.map(c => {
        const n = Number(c)
        return Number.isFinite(n) ? fmtReportTime(n) : String(c)
      }).join(', ')
    }
    return `<tr><th>${htmlEscape(k)}</th><td>${htmlEscape(val)}</td></tr>`
  }).join('')
  const annRows = anns.filter(a => a && typeof a === 'object').map(
    a => `<tr><td>${htmlEscape(a.time ?? '')}</td><td>${htmlEscape(a.note ?? '')}</td></tr>`,
  ).join('') || '<tr><td colspan="2">None</td></tr>'
  const findingsBody = String(findings || '').trim()
    ? `<pre>${htmlEscape(findings)}</pre>`
    : '<p>No findings for the current scope.</p>'
  const conv = String(conversationHtml || '').trim() || '<p>No conversation.</p>'
  const appendixOpen = mode === 'full'
  const appendix = (
    detailsBlock('Rejected evidence (out of cursor window)', rejectedHtml)
    + detailsBlock('Raw Analysis Findings', findingsBody)
    + detailsBlock('GUI state', `<table class="gui-table">${guiRows || '<tr><td>None</td></tr>'}</table>`)
    + detailsBlock('Annotations', `<table class="ann-table"><tr><th>Time</th><th>Note</th></tr>${annRows}</table>`)
    + detailsBlock('Report metadata', `<table class="meta-table">${metaRows || '<tr><td>None</td></tr>'}</table>`)
    + detailsBlock('Conversation export', conv, appendixOpen)
  )
  const note = (
    '<p class="export-note">Standalone export: <code>btfjump:</code> / '
    + '<code>jump:</code> links require BTFViewer. Timestamps above are '
    + 'readable forms of the raw cursor values.</p>'
  )
  const body = (
    `<!--TOC-->
<section class="report-card">
<h2>Executive summary</h2>
${execLines.join('\n')}
</section>
<section class="report-card">
<h2>Coverage summary</h2>
${coverageHtml}
</section>
<section class="report-card">
<h2>Ranked findings</h2>
${rankedHtml}
</section>
<section class="report-card">
<h2>Finding details</h2>
${detailHtml}
</section>
<section class="report-card">
<h2>Evidence</h2>
${evidenceHtml}
</section>
<section class="report-card">
<h2>Next action</h2>
${nextHtml}
</section>
<section class="report-card">
<h2>Appendix</h2>
${appendix}
${note}
</section>
${HTML_REPORT_TOC_SCRIPT}
`
  )
  const report = btfHtmlReportDocument('AI Diagnostic Report', body, {
    subtitle: `Saved ${stamp} · mode=${mode}`,
    extraCss: HTML_REPORT_TOC_CSS,
    docTitle: 'BTFViewer — AI Report',
  })
  // Same Expand all / Collapse all TOC chrome as Statistics HTML reports.
  return htmlApplyCollapsibleToc(report, ['Executive summary'])
}

function inTimeRange(t, lo, hi) {
  if (lo == null || hi == null) return true
  const v = Number(t)
  return Number.isFinite(v) && v >= lo && v <= hi
}

function overlapsRange(start, stop, lo, hi) {
  if (lo == null || hi == null) return true
  const a = Number(start)
  const b = Number(stop)
  return Number.isFinite(a) && Number.isFinite(b) && b > lo && a < hi
}

function mapGet(mapLike, key) {
  if (!mapLike) return undefined
  if (typeof mapLike.get === 'function') return mapLike.get(key)
  return mapLike[key]
}

function mapKeys(mapLike) {
  if (!mapLike) return []
  if (typeof mapLike.keys === 'function') return [...mapLike.keys()]
  return Object.keys(mapLike)
}

function taskCandidatesFromTrace(trace) {
  const names = [...(trace?.tasks || [])].map(String)
  for (const k of mapKeys(trace?.segByMergeKey)) names.push(String(k))
  const repr = trace?.taskRepr
  if (repr && typeof repr.forEach === 'function') {
    repr.forEach((v, k) => {
      if (v) names.push(String(v))
      names.push(String(k))
    })
  } else if (repr && typeof repr === 'object') {
    for (const [k, v] of Object.entries(repr)) {
      if (v) names.push(String(v))
      names.push(String(k))
    }
  }
  return names
}

function segsForMk(trace, mk) {
  return [...(mapGet(trace?.segByMergeKey, mk) || [])]
}

const DIST_MAX_SAMPLES = 8000
const DIST_METRIC_ALIASES = {
  execution: 'execution',
  wcet: 'execution',
  cpu: 'execution',
  slices: 'execution',
  blocking: 'blocking',
  block: 'blocking',
  wait: 'blocking',
  response: 'blocking',
  priority_inheritance: 'priority_inheritance',
  priority: 'priority_inheritance',
  pi: 'priority_inheritance',
  inherit: 'priority_inheritance',
  tick: 'tick',
  jitter: 'tick',
  period: 'tick',
}

const DIST_UNSUPPORTED_METRICS = new Set([
  'latency',
  'interrupt_latency',
  'irq_latency',
  'irq',
  'interrupt',
  'isr_latency',
  'timer_latency',
])

export function normalizeDistributionMetric(metric, task = '') {
  const raw = String(metric || '').trim().toLowerCase().replace(/[-\s]/g, '_')
  if (!raw || raw === 'auto') return String(task || '').trim() ? 'execution' : 'tick'
  if (DIST_UNSUPPORTED_METRICS.has(raw)) return ''
  return DIST_METRIC_ALIASES[raw] || (String(task || '').trim() ? 'execution' : 'tick')
}

export function distributionTraceContext(trace, task = '', metric = '', lo = null, hi = null) {
  const kind = normalizeDistributionMetric(metric, task)
  const values = []
  if (!kind) {
    return {
      values,
      metric: '',
      source: 'btf',
      truncated: false,
      task: String(task || '').trim(),
      error: 'analyze_distribution does not support interrupt latency; use query_raw_metric with interrupt_latency, or blocking for off-CPU wait',
    }
  }
  if (kind === 'tick') {
    const times = [...(trace?.tickStiTimes || trace?.tick_sti_times || [])]
    const counts = trace?.tickStiCounts || trace?.tick_sti_counts || []
    let prev = null
    let prevCount = null
    for (let i = 0; i < times.length; i++) {
      const t = Number(times[i])
      if (!Number.isFinite(t)) continue
      if (lo != null && t < lo) continue
      if (hi != null && t > hi) continue
      const count = counts[i] ?? null
      // The same count again is a caught-up tick, not an interval.
      const replay = count != null && count === prevCount
      if (prev != null && t > prev && !replay) {
        values.push(t - prev)
        if (values.length >= DIST_MAX_SAMPLES) break
      }
      prev = t
      prevCount = count
    }
    return {
      values,
      metric: kind,
      source: 'btf',
      truncated: values.length >= DIST_MAX_SAMPLES,
      task: '',
    }
  }
  const want = String(task || '').trim()
  let resolved = ''
  if (want && trace) resolved = resolveTaskKey(want, taskCandidatesFromTrace(trace)) || ''
  if (!resolved) {
    return { values: [], metric: kind, source: 'btf', truncated: false, task: want }
  }
  const mk = taskMergeKey(resolved)
  let segs = segsForMk(trace, mk)
  if (!segs.length) segs = segsForMk(trace, resolved)
  if (kind === 'execution') {
    for (const seg of segs) {
      const start = seg?.start
      const end = seg?.end
      if (start == null || end == null || !overlapsRange(start, end, lo, hi)) continue
      let dur = Number(end) - Number(start)
      if (lo != null && hi != null) {
        dur = Math.max(0, Math.min(Number(end), Number(hi)) - Math.max(Number(start), Number(lo)))
      }
      if (dur > 0) values.push(dur)
      if (values.length >= DIST_MAX_SAMPLES) break
    }
  } else if (kind === 'blocking') {
    const ordered = [...segs].sort((a, b) => Number(a?.start) - Number(b?.start))
    for (let i = 1; i < ordered.length; i++) {
      const prev = ordered[i - 1]
      const nxt = ordered[i]
      const gap = Number(nxt.start) - Number(prev.end)
      if (gap <= 0 || !inTimeRange(nxt.start, lo, hi)) continue
      values.push(gap)
      if (values.length >= DIST_MAX_SAMPLES) break
    }
  } else if (kind === 'priority_inheritance') {
    let eps = [...(mapGet(trace?.priorityEpisodesByMk, mk) || [])]
    if (!eps.length) {
      for (const ep of trace?.priorityEpisodes || []) {
        if ((ep.mk || '') === mk) eps.push(ep)
      }
    }
    for (const ep of eps) {
      const start = ep.startNs ?? ep.start_ns
      const stop = ep.stopNs ?? ep.stop_ns
      if (start == null || stop == null || !overlapsRange(start, stop, lo, hi)) continue
      const dur = Number(stop) - Number(start)
      if (dur > 0) values.push(dur)
      if (values.length >= DIST_MAX_SAMPLES) break
    }
  }
  return {
    values,
    metric: kind,
    source: 'btf',
    truncated: values.length >= DIST_MAX_SAMPLES,
    task: taskLabelInTrace(trace, resolved),
  }
}

/** The name that the app shows for a task found by `resolveTaskKey`. */
function taskLabelInTrace(trace, key) {
  const mk = taskMergeKey(String(key))
  return taskDisplayName(String(taskReprGet(trace, mk) || mk))
}

export function periodicityTraceContext(trace, task = '') {
  const tick = [...(trace?.tickStiTimes || trace?.tick_sti_times || [])]
  const rawSti = trace?.stiEvents || trace?.sti_events || []
  const sti = [...rawSti].map((ev) => {
    if (!ev || typeof ev !== 'object') return null
    if (ev.target != null || ev.time != null || ev.ns != null) {
      return {
        time: ev.time ?? ev.ns,
        target: ev.target,
        event: ev.event,
        note: ev.note,
      }
    }
    return ev
  }).filter(Boolean)
  const releases = []
  const want = String(task || '').trim()
  let label = want
  if (want && trace) {
    const resolved = resolveTaskKey(want, taskCandidatesFromTrace(trace))
    if (resolved) {
      label = taskLabelInTrace(trace, resolved)
      const mk = taskMergeKey(resolved)
      for (const s of [...segsForMk(trace, mk), ...segsForMk(trace, resolved)]) {
        const t = Number(s?.start)
        if (Number.isFinite(t)) releases.push(t)
      }
    }
  }
  return { tickTimes: tick, stiEvents: sti, releaseTimes: releases, task: label }
}

function mediumLabels(ep) {
  const list = ep?.mediumTasks || ep?.medium_tasks || []
  return list.map((item) => {
    if (typeof item === 'string') return item
    if (item && typeof item === 'object') return String(item.label || item.mk || '')
    return ''
  }).filter(Boolean)
}

/** Matches text that mentions a task by label, name or `tid:<id>`. The bare id
 * is no mention: it is also a part of pointers and other numbers. */
function taskMentionRe(...labels) {
  const parts = new Set()
  for (const label of labels) {
    for (const alias of taskMatchAliases(label)) {
      if (/^\d+$/.test(alias)) {
        parts.add(`\\btid:(?:0*${alias}|0x0*${Number(alias).toString(16)})(?![0-9a-z])`)
      } else if (!alias.startsWith('\x00') && !/^\[\d+\]$/.test(alias)) {
        // CS is not a mention of CS[4] in "CS[14]".
        const name = alias.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
        parts.add(`(?<![A-Za-z0-9_])${name}(?![A-Za-z0-9_]|\\[\\d+\\])`)
      }
    }
  }
  return new RegExp([...parts].join('|') || '(?!)', 'i')
}

/** `lo` / `hi` keep only the hits in that range (the tool itself searches the
 * whole trace, like the Find panel). `maxHits` Infinity returns all of them. */
export function searchTimelineHits(trace, query, mode = 'contains', annotations = [], representations = trace?.tagRepresentations, {
  lo = null, hi = null, maxHits = MAX_SEARCH_HITS,
} = {}) {
  const q = String(query || '').trim()
  if (!q) return { ok: false, message: 'query must be a non-empty string' }
  if (!trace) return { ok: false, message: 'No trace loaded' }
  let findMode = String(mode || 'contains').toLowerCase()
  if (findMode === 'tags' || findMode === 'tag' || findMode === 'sti') findMode = 'sti'
  const { hits, error } = computeFindHits(trace, q, findMode, annotations || [], representations)
  if (error) return { ok: false, message: error }
  const times = (hits || []).filter(t => inTimeRange(t, lo, hi))
  // Value stats (not just timestamps) so a query like "memory usage peak" can
  // be answered from a matched tag channel's own alias — trace-wide, same as
  // the rest of this Find-style search (no cursor-range scoping).
  let tagChannels = []
  if (['contains', 'exact', 'regex', 'sti'].includes(findMode)) {
    const statsByChannel = new Map(tagStatsRows(trace, null, null, representations).map(row => [row.channel, row]))
    tagChannels = matchingTagChannels(trace, q, findMode, representations).map(channel => {
      const row = statsByChannel.get(channel)
      const entry = { channel, label: tagChannelLabel(channel, representations) }
      if (row) {
        Object.assign(entry, {
          count: row.count, min: row.min, avg: row.avg, max: row.max,
          jitter: row.jitter, sigma: row.sigma, p50: row.p50, p95: row.p95, p99: row.p99,
        })
      }
      return entry
    })
  }
  return {
    ok: true,
    message: `${times.length} match(es) for ${JSON.stringify(q)} (${findMode})`,
    data: {
      tag_channels: tagChannels,
      times: times.slice(0, maxHits),
      count: times.length,
      mode: findMode,
      truncated: times.length > maxHits,
    },
  }
}

// Snake_case AI payload, key-for-key with desktop parser.interrupt_latency_rows /
// interrupt_latency_summary, so the model sees the same shape on both apps.
function irqLatencyRowPayload(row) {
  return {
    core: row.core,
    irq: row.irq,
    count: row.count,
    min_ns: row.minNs,
    avg_ns: row.avgNs,
    p50_ns: row.p50Ns,
    p95_ns: row.p95Ns,
    p99_ns: row.p99Ns,
    max_ns: row.maxNs,
    jitter_ns: row.jitterNs,
    worst_time: row.worstTime,
    hz: row.hz,
  }
}

function irqLatencySummaryPayload(summary) {
  if (!summary) return null
  return {
    groups: summary.groups,
    samples: summary.samples,
    worst_core: summary.worstCore,
    worst_irq: summary.worstIrq,
    worst_max_ns: summary.worstMaxNs,
    worst_p99_ns: summary.worstP99Ns,
    worst_jitter_ns: summary.worstJitterNs,
    worst_time: summary.worstTime,
    min_ns: summary.minNs,
  }
}

/** The lists are cut to `maxRows` for the model; Infinity is for callers that
 * calculate with them. */
export function queryRawMetric(trace, task, metric, {
  lo = null, hi = null, findingsText = '', maxRows = MAX_RAW_METRIC_ROWS,
} = {}) {
  if (!trace) return { ok: false, message: 'No trace loaded' }
  const metricId = normalizeRawMetric(metric)
  if (!metricId) {
    return {
      ok: false,
      message: `metric must be one of: ${AI_RAW_METRIC_NAMES.join(', ')}`,
    }
  }
  if (metricId === AI_RAW_METRIC_IRQ_LATENCY) {
    const rows = interruptLatencyRows(trace, lo, hi)
    const summary = interruptLatencySummary(rows)
    const rejected = interruptLatencyRejectedCount(trace, lo, hi)
    const rejectedNote = formatInterruptLatencyRejected(rejected)
    const scope = lo != null && hi != null ? { lo, hi } : null
    const data = {
      metric: metricId,
      scope,
      aggregate: true,
      count: summary ? summary.samples : 0,
      rejected,
      groups: rows.slice(0, MAX_RAW_METRIC_ROWS).map(irqLatencyRowPayload),
      summary: irqLatencySummaryPayload(summary),
      truncated: rows.length > MAX_RAW_METRIC_ROWS,
      note: 'Durations are nanoseconds from STI note ticks/Hz. Marker time is the later trace write, not interrupt entry. Max is an observed maximum, not a guaranteed bound.'
        + (rejectedNote ? ` ${rejectedNote}` : ''),
    }
    if (!summary) {
      return {
        ok: true,
        message: rejectedNote
          ? `no interrupt_latency samples in scope. ${rejectedNote}`
          : 'no interrupt_latency samples in scope',
        data,
      }
    }
    return {
      ok: true,
      message: `${summary.samples} interrupt latency sample(s); worst ${summary.worstCore} IRQ ${summary.worstIrq}`
        + (rejectedNote ? `. ${rejectedNote}` : ''),
      data,
    }
  }
  if (metricId === AI_RAW_METRIC_FINDINGS && String(task || '').trim() === '*') {
    // Suggested for a finding that names no task.
    const lines = String(findingsText || '').split('\n').filter(line => line.trim())
    return {
      ok: true,
      message: `${lines.length} finding line(s)`,
      data: {
        task: '*',
        metric: metricId,
        scope: lo != null && hi != null ? { lo, hi } : null,
        rows: lines.slice(0, MAX_RAW_METRIC_ROWS),
        count: lines.length,
        truncated: lines.length > MAX_RAW_METRIC_ROWS,
      },
    }
  }
  const resolved = resolveTaskKey(String(task || '').trim(), taskCandidatesFromTrace(trace))
  if (!resolved) return { ok: false, message: `Unknown task ${JSON.stringify(task)}` }
  const mk = taskMergeKey(resolved)
  let label = ''
  const repr = trace.taskRepr
  if (repr && typeof repr.get === 'function') label = String(repr.get(mk) || repr.get(resolved) || '')
  else if (repr && typeof repr === 'object') label = String(repr[mk] || repr[resolved] || '')
  if (!label) label = String(resolved)
  const scope = lo != null && hi != null ? { lo, hi } : null
  const data = { task: label, task_key: mk, metric: metricId, scope }

  if (metricId === AI_RAW_METRIC_FINDINGS) {
    const mention = taskMentionRe(label, resolved, taskDisplayName(label))
    const hits = String(findingsText || '').split('\n').filter(line => mention.test(line))
    data.rows = hits.slice(0, MAX_RAW_METRIC_ROWS)
    data.count = hits.length
    data.truncated = hits.length > MAX_RAW_METRIC_ROWS
    return { ok: true, message: `${hits.length} finding line(s) mentioning ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_PRIORITY) {
    let eps = [...(mapGet(trace.priorityEpisodesByMk, mk) || [])]
    if (!eps.length) {
      for (const ep of trace.priorityEpisodes || []) {
        if ((ep.mk || '') === mk) eps.push(ep)
      }
    }
    const rows = []
    for (const ep of eps) {
      const start = ep.startNs ?? ep.start_ns
      const stop = ep.stopNs ?? ep.stop_ns
      if (!overlapsRange(start, stop, lo, hi)) continue
      rows.push({
        start,
        stop,
        duration: start != null && stop != null ? Number(stop) - Number(start) : null,
        base_pri: ep.basePri ?? ep.base_pri,
        peak_pri: ep.peakPri ?? ep.peak_pri,
        inherited: Boolean(ep.inherited),
        inversion_suspect: Boolean(ep.inversionSuspect ?? ep.inversion_suspect),
        medium_tasks: mediumLabels(ep),
        pattern: ep.pattern || '',
      })
    }
    data.episodes = rows.slice(0, maxRows)
    data.count = rows.length
    data.truncated = rows.length > maxRows
    return { ok: true, message: `${rows.length} priority inheritance episode(s) for ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_EXECUTION) {
    const segs = segsForMk(trace, mk)
    const samples = []
    let total = 0
    let maxDur = 0
    let maxAt = null
    for (const seg of segs) {
      const start = seg.start
      const end = seg.end
      if (!overlapsRange(start, end, lo, hi)) continue
      let dur = Number(end) - Number(start)
      if (lo != null && hi != null) {
        dur = Math.max(0, Math.min(Number(end), Number(hi)) - Math.max(Number(start), Number(lo)))
      }
      total += dur
      if (dur >= maxDur) {
        maxDur = dur
        maxAt = start
      }
      samples.push({ start, stop: end, duration: dur, core: seg.core || '' })
    }
    data.count = samples.length
    data.total = total
    data.max = maxDur
    data.max_at = maxAt
    data.mean = samples.length ? total / samples.length : 0
    data.slices = samples.slice(0, maxRows)
    data.truncated = samples.length > maxRows
    return { ok: true, message: `${samples.length} execution slice(s) for ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_MIGRATIONS) {
    let migs = [...(mapGet(trace.migrationsByMk, mk) || [])]
    if (!migs.length) {
      for (const m of trace.migrations || []) {
        if ((m.mergeKey || m.merge_key) === mk) migs.push(m)
      }
    }
    const rows = []
    for (const m of migs) {
      const ns = m.ns
      if (!inTimeRange(ns, lo, hi)) continue
      rows.push({
        time: ns,
        from: m.fromCore || m.from_core || '',
        to: m.toCore || m.to_core || '',
      })
    }
    data.events = rows.slice(0, maxRows)
    data.count = rows.length
    data.truncated = rows.length > maxRows
    return { ok: true, message: `${rows.length} migration(s) for ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_BLOCKING) {
    const segs = [...segsForMk(trace, mk)].sort((a, b) => a.start - b.start)
    const gaps = []
    for (let i = 1; i < segs.length; i++) {
      const prev = segs[i - 1]
      const nxt = segs[i]
      const gap = Number(nxt.start) - Number(prev.end)
      if (gap <= 0 || !inTimeRange(nxt.start, lo, hi)) continue
      gaps.push({ time: nxt.start, start: prev.end, gap })
    }
    data.count = gaps.length
    data.max = gaps.reduce((m, g) => Math.max(m, g.gap), 0)
    data.total = gaps.reduce((s, g) => s + g.gap, 0)
    data.gaps = gaps.slice(0, maxRows)
    data.truncated = gaps.length > maxRows
    return { ok: true, message: `${gaps.length} off-CPU gap(s) for ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_ACTIVATION) {
    // Release latency vs a fitted ideal periodic grid (Fitted Periodic Deviation, A3).
    const evs = harvestUxEvents(trace, lo, hi)
    const row = activationLatencyRows(trace, evs, lo, hi).find(r => r.mk === mk)
    if (!row) {
      data.aggregate = true
      data.count = 0
      data.note = 'needs >= 3 activations and a detected period'
      return { ok: true, message: `no periodic activation grid for ${label}`, data }
    }
    data.aggregate = true
    data.count = row.count
    data.min = row.minNs
    data.avg = row.avgNs
    data.max = row.maxNs
    data.jitter = row.jitterNs
    data.sigma = row.sigmaNs
    data.p50 = row.p50Ns
    data.p95 = row.p95Ns
    data.p99 = row.p99Ns
    return {
      ok: true,
      message: `activation latency grid for ${label} (${row.count} activations)`,
      data,
    }
  }

  if (metricId === AI_RAW_METRIC_READY_GAP) {
    // Time the task was arguably able to run but did not (Ready-Gap, A4).
    const row = readyGapRows(trace, lo, hi).find(r => r.mk === mk)
    if (!row) {
      data.aggregate = true
      data.count = 0
      return { ok: true, message: `no ready-gap for ${label} in scope`, data }
    }
    data.aggregate = true
    data.count = row.count
    data.longest = row.longestNs
    data.total = row.totalNs
    data.avg = row.avgNs
    data.p95 = row.p95Ns
    data.preempt_pct = Math.round(Number(row.preemptPct) * 10) / 10
    return { ok: true, message: `${row.count} ready-gap(s) for ${label}`, data }
  }

  if (metricId === AI_RAW_METRIC_SWITCH_REASON) {
    // Voluntary vs forced off-CPU switch counts (Switch Reason Breakdown, A1).
    const row = switchReasonRows(trace, lo, hi).find(r => r.mk === mk)
    if (!row) {
      data.aggregate = true
      data.total = 0
      return { ok: true, message: `no off-CPU switches for ${label} in scope`, data }
    }
    data.aggregate = true
    data.preempted = row.preempted
    data.blocked = row.blocked
    data.suspended = row.suspended
    data.period_wait = row.periodWait
    data.unknown = row.unknown
    data.total = row.total
    data.preempt_rate_per_s = Math.round(Number(row.preemptRate) * 1000) / 1000
    return { ok: true, message: `${row.total} off-CPU switch(es) for ${label}`, data }
  }

  const mention = taskMentionRe(label, resolved, taskDisplayName(label))
  const rows = []
  for (const ev of trace.stiEvents || []) {
    if (!inTimeRange(ev.time, lo, hi)) continue
    if (!mention.test(`${ev.note || ''} ${ev.target || ''} ${ev.event || ''}`)) continue
    rows.push({
      time: ev.time,
      core: ev.core || '',
      target: ev.target || '',
      event: ev.event || '',
      note: ev.note || '',
    })
  }
  data.events = rows.slice(0, maxRows)
  data.count = rows.length
  data.truncated = rows.length > maxRows
  return { ok: true, message: `${rows.length} sync STI event(s) for ${label}`, data }
}

export function maxToolRounds(templateId = '') {
  return maxToolRoundsForTemplate(templateId, 4)
}

/** `current`: the running investigation, whose hypothesis statuses stay. */
export function investigateFinding(findings, findingId = '', { depth = 2, current = null } = {}) {
  const ctx = buildInvestigateContext(findings, findingId, { depth, current })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function explainFindingTool(findings, findingId = '', { level = 'technical', current = null } = {}) {
  // Depth 5: all hypotheses, or the statuses of the last ones would be lost.
  const ctx = buildInvestigateContext(findings, findingId, { depth: 5, current })
  const payload = explainFindingPayload(ctx.finding || null, {
    level,
    hypotheses: ctx.hypotheses || [],
  })
  const ok = !!payload.ok
  const message = String(payload.message || (ok ? 'ok' : 'failed'))
  const data = { ...payload }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function interpretQueryTool(question, findings = [], { cursorLo = null, cursorHi = null } = {}) {
  const payload = interpretInvestigationQuery(question, {
    findings, cursorLo, cursorHi,
  })
  const ok = !!payload.ok
  const message = String(payload.message || (ok ? 'ok' : 'failed'))
  const data = { ...payload }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function validateExperimentTool(expected = {}, actual = {}) {
  const payload = validateExperiment(expected, actual)
  const ok = !!payload.ok
  const message = String(payload.message || (ok ? 'ok' : 'failed'))
  const data = { ...payload }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

/** Set the status of one hypothesis. `current` are the hypotheses of the running
 * investigation: the others keep the status that an earlier call or the user
 * gave them. */
export function manageHypothesesTool(findings, hypothesisId, status, {
  reason = '', findingId = '', current = [],
} = {}) {
  const ctx = buildInvestigateContext(findings, findingId, { depth: 2 })
  let finding = ctx.finding
  let hyps = ctx.hypotheses || []
  let known = (current || []).filter(h => h && typeof h === 'object')
  if (known.some(h => !h.id || !h.status)) known = enrichHypotheses(known)
  if (known.length) {
    const names = new Map(hyps.map(h => [String(h.id), h.hypothesis]))
    const shared = known.filter(h => names.has(String(h.id)))
    if (shared.length && shared.every(h => names.get(String(h.id)) === h.hypothesis)) {
      const ids = new Set(known.map(h => String(h.id)))
      hyps = [...known, ...hyps.filter(h => !ids.has(String(h.id)))]
    } else if (!String(findingId || '').trim()) {
      // The investigation is about another finding than the first one.
      hyps = known
      finding = null
    }
  }
  if (!hasHypothesis(hyps, hypothesisId)) {
    const ids = hyps.map(h => h.id).join(', ') || 'none'
    return { ok: false, message: `Unknown hypothesis ${hypothesisId} (known: ${ids})` }
  }
  const updated = setHypothesisStatus(hyps, hypothesisId, status, { reason })
  return {
    ok: true,
    message: `Updated hypothesis ${hypothesisId} → ${status}`,
    data: { hypotheses: updated, finding },
  }
}

function plannerPayload(payload) {
  const ok = !!payload.ok
  const message = String(payload.message || (ok ? 'ok' : 'failed'))
  const data = { ...payload }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function planInvestigationTool(findings = [], { question = '', findingId = '' } = {}) {
  return plannerPayload(planInvestigation(findings, { question, findingId }))
}

export function suggestScopeTool(question = '', findings = [], { cursorLo = null, cursorHi = null } = {}) {
  return plannerPayload(suggestScope(question, findings, { cursorLo, cursorHi }))
}

export function detectContradictionsTool(findings = [], { hypothesis = '', metrics = {} } = {}) {
  return plannerPayload(detectContradictions(findings, { hypothesis, metrics }))
}

export function assessEvidenceSufficiencyTool(findings = [], { toolsRun = [] } = {}) {
  return plannerPayload(assessEvidenceSufficiency(findings, { toolsRun }))
}

export function clusterFindingsTool(findings = []) {
  return plannerPayload(clusterFindings(findings))
}

export function generateFingerprintTool(findings = []) {
  return plannerPayload(generateFingerprint(findings))
}

export function findSimilarInvestigationsTool(findings = [], { limit = 5 } = {}) {
  return plannerPayload(findSimilarInvestigations(findings, { limit }))
}

export function regressionLocalizeTool(candidate = {}, baseline = {}, {
  findings = [], labelA = 'A', labelB = 'B',
} = {}) {
  return plannerPayload(regressionLocalize(candidate, baseline, { findings, labelA, labelB }))
}

export function buildCausalChainTool(findings = []) {
  return plannerPayload(buildCausalChain(findings))
}

export function generateExperimentPlanTool(findings = [], { task = '', limit = 3 } = {}) {
  return plannerPayload(generateExperimentPlan(findings, { task, limit }))
}

export function recordExperimentOutcomeTool({
  change = '', predicted = '', actual = '', quality = '', findings = [],
} = {}) {
  return plannerPayload(recordExperimentOutcome({
    change, predicted, actual, quality, findings,
  }))
}

export function scoreInvestigationMetricsTool(findings = [], {
  toolsRun = [], elapsedS = null, conclusion = '', confidence = '',
} = {}) {
  return plannerPayload(scoreInvestigationTool(findings, {
    toolsRun, elapsedS, conclusion, confidence,
  }))
}

export function analyzeTemporalCausalityTool(findings = [], { task = '' } = {}) {
  return plannerPayload(analyzeTemporalCausality(findings, { task }))
}

export function dependencyTraceContext(trace, lo = null, hi = null) {
  if (!trace) {
    return { syncHolds: [], preemptions: [], migrations: [], priorityEpisodes: [] }
  }
  const objs = trace.syncObjects || trace.sync_objects
  const values = objs instanceof Map
    ? [...objs.values()]
    : Object.values(objs || {})
  const syncHolds = []
  for (const obj of values) {
    if (!obj || typeof obj !== 'object') continue
    const kind = String(obj.kind || '')
    const key = String(obj.key || `${kind}:${obj.ptr || ''}`)
    for (const h of obj.holds || []) {
      if (!h || typeof h !== 'object') continue
      const start = h.start_ns ?? h.startNs
      const stop = h.stop_ns ?? h.stopNs
      if (!overlapsRange(start, stop, lo, hi)) continue
      syncHolds.push({
        kind,
        key,
        holder: String(h.holder_label || h.holderLabel || ''),
        start_ns: start,
        stop_ns: stop,
        duration_ns: h.duration_ns ?? h.durationNs ?? 0,
        signal: Boolean(h.signal),
        span_kind: String(h.span_kind || h.spanKind || ''),
        cross_task: Boolean(h.cross_task || h.crossTask),
      })
    }
  }
  // Every pair: the graph keeps the largest once it knows the task asked about.
  const pairs = new Map()
  for (const ev of iterPreemptionEvents(trace, lo, hi)) {
    const victim = taskDisplayName(taskReprGet(trace, ev.mk) || ev.mk)
    const id = `${ev.preemptor}\n${victim}`
    const pair = pairs.get(id) || { preemptor: ev.preemptor, victim, count: 0, weight: 0 }
    pair.count++
    pair.weight += ev.durationNs
    pairs.set(id, pair)
  }
  const preemptions = [...pairs.values()].sort((a, b) => b.weight - a.weight)
  const migrations = []
  for (const m of migrationsInRange(trace, lo, hi)) {
    const mk = m.mergeKey || m.merge_key
    const raw = taskReprGet(trace, mk) || mk
    migrations.push({
      task: taskDisplayName(raw),
      from_core: m.fromCore || m.from_core || '',
      to_core: m.toCore || m.to_core || '',
    })
  }
  const episodes = []
  const allEps = trace.priorityEpisodes || trace.priority_episodes || []
  for (const ep of allEps) {
    const start = ep.start_ns ?? ep.startNs ?? ep.start
    const stop = ep.stop_ns ?? ep.stopNs ?? ep.stop
    if (!overlapsRange(start, stop, lo, hi)) continue
    const mk = ep.mk
    const label = taskDisplayName(
      taskReprGet(trace, mk) || ep.task_label || ep.taskLabel || ep.task || mk)
    episodes.push({
      task: label,
      start,
      inherited: Boolean(ep.inherited),
      inversion_suspect: Boolean(ep.inversion_suspect ?? ep.inversionSuspect),
      medium_tasks: mediumLabels(ep),
    })
  }
  return {
    syncHolds,
    preemptions,
    migrations,
    priorityEpisodes: episodes,
  }
}

export function buildTaskDependencyGraphTool(findings = [], {
  task = '',
  edges = null,
  syncHolds = [],
  preemptions = [],
  migrations = [],
  priorityEpisodes = [],
} = {}) {
  return plannerPayload(buildTaskDependencyGraph(findings, {
    task, edges, syncHolds, preemptions, migrations, priorityEpisodes,
  }))
}

export function decomposeResponseTimeTool(findings = [], { task = '' } = {}) {
  return plannerPayload(decomposeResponseTime(findings, { task }))
}

export function rankRootCausesTool(findings = [], { hypotheses = [] } = {}) {
  return plannerPayload(rankRootCauses(findings, { hypotheses }))
}

export function verifyClaimTool(claim = '', {
  claimType = 'causal', subject = '', object = '', evidence = [], findings = [],
  cursorLo = null, cursorHi = null,
} = {}) {
  return plannerPayload(verifyClaim(claim, {
    claimType, subject, object, evidence, findings, cursorLo, cursorHi,
  }))
}

export function challengeConclusionTool(conclusion = '', {
  findings = [], hypotheses = [],
} = {}) {
  return plannerPayload(challengeConclusion(conclusion, { findings, hypotheses }))
}

export function investigationMemoryTool(action = 'recall', {
  record = null, findings = [], limit = 5,
} = {}) {
  return plannerPayload(investigationMemory(action, { record, findings, limit }))
}

/** A window given in ns in the unit of the trace, which evidence times have. */
function windowInTraceUnits(ns, timeScale) {
  return ns == null ? null : Number(ns) / (NS_PER_UNIT[timeScale] ?? 1)
}

export function clusterIncidentsTool(findings = [], { windowNs = 1e6, timeScale = 'ns' } = {}) {
  const ns = Number(windowNs) || 1e6
  const payload = clusterIncidents(findings, { windowNs: windowInTraceUnits(ns, timeScale) })
  return plannerPayload({ ...payload, window_ns: ns })
}

export function closeInvestigationTool(conclusion = '', {
  findings = [], experiments = [], confidence = '',
} = {}) {
  return plannerPayload(closeInvestigation(conclusion, { findings, experiments, confidence }))
}

export function analyzeDistributionTool(values = [], {
  findings = [], metric = '', source = '', task = '', truncated = false,
} = {}) {
  return plannerPayload(analyzeDistribution(values, {
    findings, metric, source, task, truncated,
  }))
}

export function analyzePeriodicityTool(times = [], {
  findings = [], expected = null, source = '', durations = [],
  tickTimes = [], stiEvents = [], releaseTimes = [], lo = null, hi = null, task = '',
} = {}) {
  return plannerPayload(analyzePeriodicity(times, {
    findings, expected, source, durations, tickTimes, stiEvents, releaseTimes, lo, hi, task,
  }))
}

export function summarizeInvestigationContextTool(findings = [], {
  hypotheses = [], toolsRun = [], conclusion = '',
} = {}) {
  return plannerPayload(summarizeInvestigationContext(findings, {
    hypotheses, toolsRun, conclusion,
  }))
}

export { loadExperimentOutcomes, experimentOutcomes, setInvestigationMemory, investigationMemoryStore }

function eventsFromMetricPayload(payload, metric, task) {
  const data = payload && typeof payload === 'object' ? payload.data : null
  if (!data || typeof data !== 'object') return []
  const out = []
  if (metric === AI_RAW_METRIC_PRIORITY) {
    for (const ep of data.episodes || []) {
      const t = ep.start
      if (t == null) continue
      let detail = `PI base=${ep.base_pri} peak=${ep.peak_pri}`
      if (ep.inversion_suspect) detail += ' inversion_suspect'
      let stop = ep.stop
      const dur = ep.duration
      if (stop == null && t != null && dur != null) {
        const n = Number(t) + Number(dur)
        if (Number.isFinite(n)) stop = n
      }
      out.push({
        time: t, kind: 'priority', detail, task,
        start: t, stop, duration: dur,
      })
    }
  } else if (metric === AI_RAW_METRIC_EXECUTION) {
    for (const sl of data.slices || []) {
      const t = sl.start
      if (t == null) continue
      let stop = sl.stop
      const dur = sl.duration
      if (stop == null && t != null && dur != null) {
        const n = Number(t) + Number(dur)
        if (Number.isFinite(n)) stop = n
      }
      out.push({
        time: t,
        kind: 'execution',
        detail: `dur=${sl.duration} core=${sl.core}`,
        task,
        core: sl.core || '',
        start: t,
        stop,
        duration: dur,
      })
    }
  } else if (metric === AI_RAW_METRIC_MIGRATIONS) {
    for (const row of data.events || data.migrations || []) {
      const t = row.time
      if (t == null) continue
      out.push({
        time: t,
        kind: 'migration',
        detail: `${row.from}→${row.to}`,
        task,
        core: row.to || '',
      })
    }
  } else if (metric === AI_RAW_METRIC_BLOCKING) {
    for (const row of data.gaps || []) {
      const t = row.start ?? row.time
      if (t == null) continue
      const gap = row.duration ?? row.gap
      let stop = null
      if (t != null && gap != null) {
        const n = Number(t) + Number(gap)
        if (Number.isFinite(n)) stop = n
      }
      out.push({
        time: t,
        kind: 'blocking',
        detail: String(gap ?? 'block'),
        task,
        start: t,
        stop,
        duration: gap,
      })
    }
  } else if (metric === AI_RAW_METRIC_SYNC) {
    for (const row of data.events || []) {
      const t = row.time
      if (t == null) continue
      out.push({
        time: t,
        kind: 'sync',
        detail: `${row.event || ''} ${row.target || ''} ${row.note || ''}`.trim(),
        task,
        core: row.core || '',
      })
    }
  }
  return out
}

export function correlateTaskEvents(trace, task, {
  aroundTime = null,
  window = 0,
  lo = null,
  hi = null,
  findingsText = '',
  annotations = [],
} = {}) {
  if (!trace) return { ok: false, message: 'No trace loaded' }
  const taskName = String(task || '').trim()
  if (!taskName) return { ok: false, message: 'task is required' }
  const events = []
  let total = 0 // with those that the queries cut off
  // Around a time the first rows of the trace are not the ones to look at.
  const whole = aroundTime != null
  for (const metric of [
    AI_RAW_METRIC_BLOCKING,
    AI_RAW_METRIC_EXECUTION,
    AI_RAW_METRIC_MIGRATIONS,
    AI_RAW_METRIC_SYNC,
    AI_RAW_METRIC_PRIORITY,
  ]) {
    const payload = queryRawMetric(trace, taskName, metric, {
      lo, hi, findingsText, maxRows: whole ? Infinity : MAX_RAW_METRIC_ROWS,
    })
    if (!payload.ok) continue
    const found = eventsFromMetricPayload(payload, metric, taskName)
    if (metric === AI_RAW_METRIC_BLOCKING && lo != null) {
      // The gap may begin before the first cursor; its place in the list may not.
      for (const ev of found) ev.time = Math.max(ev.time, lo)
    }
    // Not push(...found): that may be more than the call stack holds.
    for (const ev of found) events.push(ev)
    total += payload.data.truncated ? payload.data.count : found.length
  }
  const search = searchTimelineHits(trace, taskName, 'contains', annotations, undefined, {
    lo, hi, maxHits: whole ? Infinity : MAX_SEARCH_HITS,
  })
  if (search.ok) {
    for (const t of search.data?.times || []) {
      const n = Number(t)
      if (!Number.isFinite(n)) continue
      events.push({ time: n, kind: 'search', detail: taskName, task: taskName })
    }
    total += search.data.count
  }
  const ctx = buildCorrelationTimeline(events, {
    task: taskName,
    aroundTime,
    window: Number(window) || 0,
    total: whole ? 0 : total,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  if (lo != null && hi != null) data.scope = { lo, hi }
  return { ok, message, data }
}

export function findCriticalPathTask(trace, task, {
  timestamp = null,
  window = 2000,
  lo = null,
  hi = null,
  annotations = [],
} = {}) {
  if (!trace) return { ok: false, message: 'No trace loaded' }
  const taskName = String(task || '').trim()
  if (!taskName) return { ok: false, message: 'task is required' }
  const corr = correlateTaskEvents(trace, taskName, {
    aroundTime: timestamp,
    window: Number(window) || 2000,
    lo,
    hi,
    annotations,
  })
  if (!corr.ok) return corr
  const data = corr.data && typeof corr.data === 'object' ? corr.data : {}
  const ctx = buildCriticalPath(data.events || [], {
    task: taskName,
    timestamp,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const out = { ...ctx }
  delete out.ok
  delete out.message
  out.correlation = data.correlation
  if (data.scope) out.scope = data.scope
  return { ok, message, data: out }
}

export function detectAnomaliesFinding(findings, { limit = 10 } = {}) {
  const ctx = detectAnomalies(findings, { limit })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function generateReportFinding(findings, {
  reportType = 'performance', findingId = '', compare = null,
} = {}) {
  const ctx = generateStructuredReport(findings, {
    reportType, focusId: findingId, compare,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function comparePerformanceTabs(baselineASummary, candidateBSummary, {
  labelA = 'A', labelB = 'B',
} = {}) {
  // First argument is Baseline A (Trace A), second is Candidate B (Trace B);
  // verdicts describe Candidate B versus Baseline A.
  const snapBase = snapshotFromSummary(baselineASummary || {}, { name: labelA })
  const snapCand = snapshotFromSummary(candidateBSummary || {}, { name: labelB })
  const ctx = comparePerformanceMetrics(snapBase, snapCand, { labelA, labelB })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function budgetTaskRowsFromFindings(findings) {
  const rows = []
  const seen = new Set()
  for (const a of (detectAnomalies(findings || [], { limit: 40 }).anomalies || [])) {
    const task = String(a.task || '').trim()
    if (!task || seen.has(task)) continue
    seen.add(task)
    rows.push({ task })
  }
  return rows
}

const BUDGET_ROW_METRICS = [
  'wcet_us', 'response_us', 'deadline_us', 'exec_max_us', 'blocking_max_us',
]

/**
 * Longest slice and wait of the tasks in `budgets` and of bare `rows`.
 * Returns the rows, `budgets` also under the names of the rows, and what no
 * measurement was found for.
 */
function measuredBudgetRows(trace, rows, budgets, { lo = null, hi = null } = {}) {
  const candidates = taskCandidatesFromTrace(trace)
  const labelOf = (key) => {
    const mk = taskMergeKey(key)
    return taskDisplayName(String(mapGet(trace.taskRepr, mk) || mk))
  }
  const isGiven = r => BUDGET_ROW_METRICS.some(k => r[k] != null)
  const allBudgets = { ...budgets }
  const out = rows.filter(isGiven)
  const have = new Set(out.map(r => String(r.task || '').trim()))
  const names = []
  const missing = []
  for (const [key, bud] of Object.entries(budgets)) {
    const bare = key.trim()
    const hit = resolveTaskKey(key, candidates)
    // A bare name is the budget of all tasks that have it.
    const labels = hit ? [labelOf(hit)] : [...new Set(candidates.map(labelOf))]
      .filter(label => label.split('[', 1)[0] === bare).sort()
    if (!labels.length && !have.has(bare)) missing.push(`${key} (no such task)`)
    for (const label of labels) {
      if (!(label in allBudgets)) allBudgets[label] = bud
      names.push(label)
    }
  }
  for (const row of rows) {
    if (isGiven(row)) continue
    const hit = resolveTaskKey(String(row.task || ''), candidates)
    if (hit) names.push(labelOf(hit))
  }
  const toUs = v => traceUnitsToNs(v, trace.timeScale) / 1000
  for (const label of names) {
    if (have.has(label)) continue
    have.add(label)
    const row = { task: label }
    let bud = allBudgets[label] || allBudgets[label.split('[', 1)[0]]
    if (!bud || typeof bud !== 'object') bud = {}
    const exec = queryRawMetric(trace, label, AI_RAW_METRIC_EXECUTION, { lo, hi }).data
    if (exec?.count) {
      row.wcet_us = toUs(exec.max)
      if ('exec_max_us' in bud || 'exec_us' in bud) row.exec_max_us = row.wcet_us
      const block = queryRawMetric(trace, label, AI_RAW_METRIC_BLOCKING, { lo, hi }).data
      row.blocking_max_us = toUs(block?.max || 0)
    }
    // Response and deadline are not guessed: a wait may just be the period.
    for (const k of Object.keys(bud)) {
      if (!(k in row) && !(`${k.slice(0, -3)}_max_us` in row)) missing.push(`${label} ${k}`)
    }
    out.push(row)
  }
  return { rows: out, budgets: allBudgets, missing }
}

/** Whether checkTaskBudgets finds a limit in the budget of a task. */
function hasBudgetLimit(budget) {
  if (!budget || typeof budget !== 'object' || Array.isArray(budget)) return false
  return BUDGET_ROW_METRICS.some((key) => {
    const limit = Number(key in budget ? budget[key] : budget[key.replace('_max', '')])
    return Number.isFinite(limit) && limit > 0
  })
}

/** Check budgets; `trace` gives the measured values the rows lack. */
export function checkBudgetFinding(tasks = null, budgets = null, {
  findings = null, trace = null, lo = null, hi = null,
} = {}) {
  let rows = (Array.isArray(tasks) ? tasks : []).filter(r => r && typeof r === 'object')
  if (!rows.length) rows = budgetTaskRowsFromFindings(findings || [])
  let limits = budgets && typeof budgets === 'object' ? budgets : {}
  let missing = []
  const given = Object.entries(limits)
  const noLimit = given.filter(([, bud]) => !hasBudgetLimit(bud)).map(([key]) => key)
  if (trace) ({ rows, budgets: limits, missing } = measuredBudgetRows(trace, rows, limits, { lo, hi }))
  const ctx = checkTaskBudgets(rows, limits)
  const ok = !!ctx.ok
  let message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  if (missing.length) {
    data.not_measured = missing
    message += `; not measured: ${missing.join(', ')}`
  }
  if (noLimit.length) {
    data.budgets_applied = noLimit.length < given.length
    data.budgets_without_limit = noLimit
    message += `; not checked, no limit given: ${noLimit.join(', ')}`
      + ` (a budget is an object with ${BUDGET_ROW_METRICS.join(', ')})`
  }
  return { ok, message, data }
}

export function optimizeFinding(findings, { limit = 5 } = {}) {
  const ctx = buildOptimizationAdvice(findings, { limit })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function explainRegressionFromCompare(compare, findings = null) {
  const ctx = explainRegression(compare, findings)
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export { formatBookmarkLabel }

export function investigationReplayFinding(findings, findingId = '', {
  conclusion = '', toolsRun = null, evidenceTimes = null, plan = null,
} = {}) {
  const finding = (findings?.length || findingId)
    ? resolveFinding(findings || [], findingId)
    : null
  const ctx = buildInvestigationReplay({
    finding,
    plan,
    toolsRun,
    conclusion,
    evidenceTimes,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

/** What the simulator needs. The gaps are in ns, the rest in the unit of the trace. */
export function gatherSimulationInputs(trace, task, {
  lo = null, hi = null, findingsText = '',
} = {}) {
  let slices = []
  let migrations = []
  let blockingGaps = []
  let label = String(task || '').trim()
  if (label && trace) {
    const opts = { lo, hi, findingsText, maxRows: Infinity }
    const exec = queryRawMetric(trace, label, 'execution', opts)
    if (exec.ok && exec.data) {
      slices = [...(exec.data.slices || [])]
      label = String(exec.data.task || label)
    }
    const mig = queryRawMetric(trace, label, 'migrations', opts)
    if (mig.ok && mig.data) migrations = [...(mig.data.events || [])]
    const blk = queryRawMetric(trace, label, 'blocking', opts)
    if (blk.ok && blk.data) {
      blockingGaps = (blk.data.gaps || [])
        .map(g => ({ ...g, gap: traceUnitsToNs(g.gap, trace.timeScale) }))
    }
  }
  let coreUtils = []
  if (trace) {
    try {
      coreUtils = coreUtilPctRows(trace, lo, hi).map(r => [r.core, r.pct])
    } catch {
      coreUtils = []
    }
  }
  return { task: label, slices, migrations, blockingGaps, coreUtils }
}

export function whatIfEstimate(change, {
  task = '', findings = null, baselineMetrics = null,
  slices = null, migrations = null, blockingGaps = null, coreUtils = null,
} = {}) {
  const hasMetrics = !!(
    (slices && slices.length)
    || (migrations && migrations.length)
    || (blockingGaps && blockingGaps.length)
    || (coreUtils && coreUtils.length)
  )
  const ctx = hasMetrics
    ? simulateWhatIf({
      change, task, slices, migrations, blockingGaps, coreUtils, findings,
    })
    : estimateWhatIf({ change, task, findings, baselineMetrics })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function optimizeExperimentFinding({
  task = '', findings = null,
  slices = null, migrations = null, blockingGaps = null, coreUtils = null,
  limit = 5,
} = {}) {
  const ctx = runOptimizationExperiments({
    task, slices, migrations, blockingGaps, coreUtils, findings, limit,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function analyzeTracesSnapshots(snapshots) {
  const ctx = analyzeMultiTraces(snapshots)
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function baselineScoreFinding(snapshot, { profile = null, task = '' } = {}) {
  let scoped = snapshot
  const taskS = String(task || '').trim()
  if (taskS) {
    const tasks = (snapshot && typeof snapshot === 'object' && snapshot.tasks
      && typeof snapshot.tasks === 'object') ? snapshot.tasks : {}
    // The model may give an id, a bare name or "[core/id]name".
    const names = Object.keys(tasks)
    const key = names.includes(taskS)
      ? taskS
      : resolveTaskKey(taskS, names) || resolveTaskKey(taskDisplayName(taskS), names)
    scoped = { tasks: Object.fromEntries(Object.entries(tasks).filter(([k]) => k === key)) }
  }
  const ctx = scoreAgainstBaseline(profile, scoped)
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function recommendExperimentsFinding(findings, { findingId = '', task = '', limit = 5 } = {}) {
  const ctx = recommendValidationExperiments(findings, { findingId, task, limit })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

function mediumLabelsFromEpisode(ep) {
  const list = ep?.medium_tasks || ep?.mediumTasks || []
  return list.map((item) => {
    if (typeof item === 'string') return item
    if (item && typeof item === 'object') return String(item.label || item.mk || '')
    return ''
  }).filter(Boolean)
}

function gatherPriorityEpisodes(trace, { lo = null, hi = null } = {}) {
  const out = []
  if (!trace) return out
  const allEps = trace.priorityEpisodes || []
  const reprMap = trace.taskRepr
  for (const ep of allEps) {
    const mk = ep?.mk
    const start = ep.startNs ?? ep.start_ns
    const stop = ep.stopNs ?? ep.stop_ns
    if (!overlapsRange(start, stop, lo, hi)) continue
    let label = ''
    if (reprMap && typeof reprMap.get === 'function') label = String(reprMap.get(mk) || '')
    else if (reprMap && typeof reprMap === 'object') label = String(reprMap[mk] || '')
    if (!label) label = String(mk || '')
    out.push({
      task: label,
      start,
      stop,
      duration: (start == null || stop == null) ? null : Number(stop) - Number(start),
      base_pri: ep.basePri ?? ep.base_pri,
      peak_pri: ep.peakPri ?? ep.peak_pri,
      inherited: Boolean(ep.inherited),
      inversion_suspect: Boolean(ep.inversionSuspect ?? ep.inversion_suspect),
      medium_tasks: mediumLabelsFromEpisode(ep),
      pattern: ep.pattern || '',
    })
  }
  return out
}

export function detectPriorityInversionHost(trace, findings = null, {
  task = '', window = null, lo = null, hi = null,
} = {}) {
  if (!trace) return { ok: false, message: 'No trace loaded' }
  // The medium tasks of an episode are display names; name the other tasks so too.
  let episodes = gatherPriorityEpisodes(trace, { lo, hi })
    .map(e => ({ ...e, task: taskDisplayName(e.task) }))
  let taskS = String(task || '').trim()
  if (taskS) {
    const resolved = resolveTaskKey(taskS, taskCandidatesFromTrace(trace))
    if (resolved) {
      const mk = taskMergeKey(resolved)
      taskS = taskDisplayName(String(mapGet(trace.taskRepr, mk) || mk))
    } else {
      episodes = []
    }
  }
  const ctx = detectPriorityInversion(episodes, findings, {
    task: taskS, window: windowInTraceUnits(window, trace.timeScale),
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function findRelatedFindingsFinding(findings, {
  findingId = '', task = '', metric = '', window = null, limit = 10, timeScale = 'ns',
} = {}) {
  const ctx = findRelatedFindings(findings, {
    findingId, task, metric, window: windowInTraceUnits(window, timeScale), limit,
  })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

const COMPARE_TASKS_METRICS = [
  AI_RAW_METRIC_EXECUTION, AI_RAW_METRIC_BLOCKING, AI_RAW_METRIC_MIGRATIONS, AI_RAW_METRIC_PRIORITY,
]

export function compareTasksHost(trace, taskA, taskB, {
  metrics = null, lo = null, hi = null, findingsText = '',
} = {}) {
  if (!trace) return { ok: false, message: 'No trace loaded' }
  const aTask = String(taskA || '').trim()
  const bTask = String(taskB || '').trim()
  if (!aTask || !bTask) return { ok: false, message: 'task_a and task_b must be non-empty strings' }
  let wanted = (metrics || []).map(m => normalizeRawMetric(m)).filter(m => COMPARE_TASKS_METRICS.includes(m))
  if (!wanted.length) wanted = [...COMPARE_TASKS_METRICS]
  let labelA = aTask
  let labelB = bTask
  const dataA = {}
  const dataB = {}
  for (const metric of wanted) {
    const resA = queryRawMetric(trace, aTask, metric, { lo, hi, findingsText })
    if (resA.ok) {
      const d = (resA.data && typeof resA.data === 'object') ? resA.data : {}
      dataA[metric] = d
      labelA = String(d.task || labelA)
    }
    const resB = queryRawMetric(trace, bTask, metric, { lo, hi, findingsText })
    if (resB.ok) {
      const d = (resB.data && typeof resB.data === 'object') ? resB.data : {}
      dataB[metric] = d
      labelB = String(d.task || labelB)
    }
  }
  const ctx = compareTasksMetrics(labelA, labelB, dataA, dataB, { metrics: wanted })
  const ok = !!ctx.ok
  const message = String(ctx.message || (ok ? 'ok' : 'failed'))
  const data = { ...ctx }
  delete data.ok
  delete data.message
  return { ok, message, data }
}

export function exportInvestigationPackage({
  traceName = '', scope = '', finding = null, plan = null, toolsRun = null,
  queries = null, evidence = null, conclusion = '', confidence = '',
  alternatives = null, evidenceTimes = null, timestamp = '',
} = {}) {
  return buildInvestigationPackage({
    traceName, scope, finding, plan, toolsRun, queries, evidence,
    conclusion, confidence, alternatives, evidenceTimes, timestamp,
  })
}
