<template>
  <!-- Floating tool window (Desktop Tool parity): Timeline stays clickable. -->
  <div
    class="analysis-tool-host"
    :class="{ 'analysis-tool-host-free': dialogPos }"
  >
    <div
      ref="dialogEl"
      class="analysis-dialog"
      role="dialog"
      aria-modal="false"
      aria-label="Analysis Findings"
      :style="dialogStyle"
    >
      <div
        class="analysis-header"
        @pointerdown="onHeaderPointerDown"
      >
        <div class="analysis-title">
          Analysis Findings{{ scopeLabel }}
        </div>
        <button
          class="app-close-x"
          type="button"
          title="Close"
          aria-label="Close"
          @pointerdown.stop
          @click="emit('close')"
        >
          ×
        </button>
      </div>
      <AnalysisContextStrip
        :context="analysisContext"
        :stale="contextStale"
        :show-clear-filters="showClearFilters"
        :on-clear-filters="onClearFilters"
        @recalculate="emit('recalculate-context')"
      />
      <div class="analysis-queue">
        <button
          v-for="q in queueTabs"
          :key="q.id"
          type="button"
          class="analysis-queue-btn"
          :class="{ active: activeQueue === q.id }"
          @click="activeQueue = q.id"
        >
          {{ q.label }} ({{ counts[q.id] || 0 }})
        </button>
      </div>
      <div class="analysis-filters">
        <label class="analysis-filter-field">
          <span class="analysis-filter-label">Severity</span>
          <DomSelect
            v-model="filterSeverity"
            class="analysis-filter-select"
            aria-label="Severity"
            :options="severityOptions"
          />
        </label>
        <label class="analysis-filter-field">
          <span class="analysis-filter-label">Evidence</span>
          <DomSelect
            v-model="filterEvidence"
            class="analysis-filter-select"
            aria-label="Evidence"
            :options="evidenceOptions"
          />
        </label>
        <label class="analysis-filter-field">
          <span class="analysis-filter-label">Category</span>
          <DomSelect
            v-model="filterCategory"
            class="analysis-filter-select"
            aria-label="Category"
            :options="categoryOptions"
          />
        </label>
        <label class="analysis-filter-field">
          <span class="analysis-filter-label">Sort</span>
          <DomSelect
            v-model="sortBy"
            class="analysis-filter-select analysis-filter-select-sort"
            aria-label="Sort"
            :options="sortOptions"
          />
        </label>
        <label class="analysis-filter-check">
          <input
            v-model="groupIncidents"
            type="checkbox"
          >
          Group incidents
        </label>
      </div>
      <div
        ref="bodyEl"
        class="analysis-body"
      >
        <ul
          v-if="displayRows.length"
          class="analysis-list"
          :style="listStyle"
        >
          <template
            v-for="(row, i) in displayRows"
            :key="row.kind === 'header' ? `h-${row.incident_id}` : (row.id || i)"
          >
            <li
              v-if="row.kind === 'header'"
              class="analysis-incident-header"
              :class="{ collapsed: collapsedIncidents[row.incident_id] }"
              @click="toggleIncident(row.incident_id)"
            >
              <span class="incident-toggle">{{ collapsedIncidents[row.incident_id] ? '▸' : '▾' }}</span>
              {{ row.label }}
              <span class="incident-count">{{ row.count }} related</span>
            </li>
            <li
              v-else-if="!row.incident_id || !collapsedIncidents[row.incident_id]"
              class="analysis-row"
              :class="[
                `sev-${row.severity || 'info'}`,
                { 'sev-ok': row.id === 'load_balance_ok' },
                { selected: selectedId === (row.id || '') && (row.id || '') },
                { 'in-incident': !!row.incident_id },
              ]"
              @click="selectedId = row.id || ''"
            >
              <div class="finding-title">
                {{ severityGlyph(row) }}{{ clusterPrefix(row) }}{{ row.observation || row.title }}
              </div>
              <div
                v-if="rowMeta(row)"
                class="finding-meta"
              >
                {{ rowMeta(row) }}
              </div>
            </li>
          </template>
        </ul>
        <div
          v-else
          class="analysis-list analysis-empty"
          :style="listStyle"
        >
          No findings in this queue
        </div>

        <div
          class="analysis-divider"
          @pointerdown="onDividerPointerDown"
        />

        <div class="analysis-detail">
          <div
            v-if="!selectedFinding"
            class="analysis-detail-empty"
          >
            Select a finding to see details.
          </div>
          <template v-else>
            <div
              class="analysis-detail-title"
              :class="[`sev-${selectedFinding.severity || 'info'}`,
                       { 'sev-ok': selectedFinding.id === 'load_balance_ok' }]"
            >
              {{ clusterPrefix(selectedFinding) }}{{ selectedFinding.observation || selectedFinding.title }}
            </div>
            <div class="analysis-detail-body">
              {{ selectedFinding.why_it_matters || selectedFinding.text }}
            </div>
            <div
              v-if="selectedFinding.evidence_strength_label"
              class="analysis-detail-meta"
            >
              Evidence strength: {{ selectedFinding.evidence_strength_label }}
            </div>
            <div
              v-if="selectedFinding.evidence_text"
              class="analysis-detail-meta mono"
            >
              Evidence: {{ selectedFinding.evidence_text }}
            </div>
            <div
              v-if="selectedFinding.check_next"
              class="analysis-detail-checknext"
            >
              Check next: {{ selectedFinding.check_next }}
            </div>
            <div
              v-if="dismissReason(selectedFinding)"
              class="analysis-detail-meta italic"
            >
              Dismissed: {{ dismissReason(selectedFinding) }}
            </div>

            <hr class="analysis-detail-rule">
            <div class="analysis-scope-text">
              {{ scopeHint }}
            </div>
            <div class="analysis-detail-actions">
              <button
                type="button"
                class="analysis-btn"
                title="Suggestion only — place C1–C2 on the recommended window and zoom the timeline"
                @click="applyScope"
              >
                Apply cursors
              </button>
              <button
                type="button"
                class="analysis-btn"
                title="Jump to Timeline Evidence for the selected finding (does not change Scope or Filters)"
                @click="showEvidence"
              >
                {{ showOnTimelineLabel }}
              </button>
              <button
                type="button"
                class="analysis-btn analysis-btn-primary"
                :disabled="!statisticsSectionId"
                :title="statisticsSectionId
                  ? 'Open the related Statistics section (does not change Scope, Filters, or Limit to cursors)'
                  : 'No specific Statistics section is associated with this finding'"
                @click="openStatistics"
              >
                Open Statistics
              </button>
            </div>

            <hr class="analysis-detail-rule">
            <div class="analysis-detail-actions">
              <button
                type="button"
                class="analysis-btn"
                :disabled="!selectedFinding?.id"
                @click="toggleDone"
              >
                {{ isDone ? 'Undo' : 'Done' }}
              </button>
              <button
                type="button"
                class="analysis-btn"
                :disabled="!selectedFinding?.id"
                @click="toggleDismiss"
              >
                {{ isDismissed ? 'Restore' : 'Dismiss…' }}
              </button>
              <button
                type="button"
                class="analysis-btn"
                :disabled="!selectedFinding?.id"
                title="Add this finding as an observation in the Investigation notebook"
                @click="addToInvestigation"
              >
                Add to investigation
              </button>
            </div>
          </template>
        </div>
      </div>

      <div class="analysis-footer">
        <div class="analysis-footer-row">
          <div class="analysis-menu-wrap">
            <button
              ref="askAiBtn"
              type="button"
              class="analysis-btn"
              :title="aiEnabled
                ? 'Ask AI about findings'
                : 'Enable AI Assistant in Settings → AI'"
              @click.stop="toggleAskAi"
            >
              Ask AI ▾
            </button>
          </div>
          <div class="analysis-menu-wrap">
            <button
              ref="moreBtn"
              type="button"
              class="analysis-btn"
              title="Save or export findings"
              @click.stop="toggleMore"
            >
              More ▾
            </button>
          </div>
          <div class="analysis-footer-spacer" />
          <button
            type="button"
            class="analysis-btn"
            title="Close"
            @click="emit('close')"
          >
            Close
          </button>
        </div>
      </div>
    </div>
    <Teleport to="body">
      <div
        v-if="askAiOpen"
        ref="askAiMenuEl"
        class="analysis-popup-menu"
        role="menu"
        :style="askAiMenuStyle"
        @click.stop
      >
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="askAi('findings')"
        >
          Query findings…
        </button>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="askAi('investigate')"
        >
          Investigate…
        </button>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="askAi({ template: 'verify', findingId: selectedId })"
        >
          Verify…
        </button>
        <div class="analysis-popup-group">
          <div class="analysis-popup-label">
            Explain
          </div>
          <button
            v-for="lv in explainLevels"
            :key="lv.id"
            type="button"
            class="analysis-popup-item"
            role="menuitem"
            @click="explainFinding(lv.id)"
          >
            {{ lv.label }}
          </button>
        </div>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="askAi({ template: 'auto_investigate', findingId: selectedId })"
        >
          Auto investigate…
        </button>
      </div>
      <div
        v-if="moreOpen"
        ref="moreMenuEl"
        class="analysis-popup-menu"
        role="menu"
        :style="moreMenuStyle"
        @click.stop
      >
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="moreAction('save-recipe')"
        >
          Save recipe…
        </button>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="moreAction('save-story')"
        >
          Story…
        </button>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          @click="moreAction('save-text')"
        >
          Save as text…
        </button>
        <button
          type="button"
          class="analysis-popup-item"
          role="menuitem"
          :disabled="contextStale"
          :title="contextStale
            ? 'Recalculate with current context before exporting'
            : 'Export current Analysis Findings with the portable session and analysis context'"
          @click="moreAction('export-evidence-pack')"
        >
          Export Evidence Pack…
        </button>
      </div>
    </Teleport>
  </div>
</template>

<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { EXPLAIN_LEVELS } from '../utils/aiCase.js'
import { analysisDashboard } from '../utils/aiPlanner.js'
import { bestFindingScope } from '../utils/uxExplore.js'
import { SEMANTIC_GLYPHS } from '../utils/semanticColors.js'
import { formatAnalysisFindingsText, FINDING_SECTION_MAP } from '../utils/workflowAnalysis.js'
import AnalysisContextStrip from './AnalysisContextStrip.vue'
import DomSelect from './DomSelect.vue'
import {
  filterFindingsTriage,
  filterByQueue,
  queueCounts,
  applyTriageAction,
  normalizeTriageState,
  findingQueueStatus,
  findingFilterFacets,
  groupFindingsByIncident,
  SORT_SEVERITY,
  SORT_KEYS,
  SORT_LABELS,
  QUEUE_OPEN,
  QUEUE_DONE,
  QUEUE_DISMISSED,
} from '../utils/findingsTriage.js'
import { SHOW_ON_TIMELINE_LABEL } from '../utils/evidenceHistory.js'

const props = defineProps({
  findings: { type: Array, default: () => [] },
  scopeLabel: { type: String, default: '' },
  analysisContext: { type: Object, default: null },
  contextStale: { type: Boolean, default: false },
  showClearFilters: { type: Boolean, default: false },
  onClearFilters: { type: Function, default: null },
  aiEnabled: { type: Boolean, default: true },
  uxEvents: { type: Array, default: () => [] },
  timeMin: { type: Number, default: 0 },
  timeMax: { type: Number, default: 0 },
  qualityWarnings: { type: Array, default: () => [] },
  triageState: { type: Object, default: null },
})

const emit = defineEmits([
  'close', 'query-ai', 'apply-scope', 'open-statistics', 'show-evidence',
  'save-recipe', 'save-story', 'export-evidence-pack', 'recalculate-context',
  'add-to-investigation', 'update:triageState', 'update:selectedId',
])

const showOnTimelineLabel = SHOW_ON_TIMELINE_LABEL
const filterSeverity = ref('')
const filterEvidence = ref('')
const filterCategory = ref('')
const sortBy = ref(SORT_SEVERITY)
const groupIncidents = ref(true)
const collapsedIncidents = ref({})

// ---- master/detail divider (persisted to localStorage) ----------------
const SPLIT_LS_KEY = 'btfviewer.analysisFindings.splitPx'
const bodyEl = ref(null)
let _splitDrag = null

function loadSplitPx() {
  try {
    const v = parseInt(window.localStorage.getItem(SPLIT_LS_KEY) || '', 10)
    return Number.isFinite(v) && v >= 160 ? v : null
  } catch { return null }
}

const splitPx = ref(loadSplitPx())
const listStyle = computed(() => (splitPx.value ? { flex: `0 0 ${splitPx.value}px` } : {}))

function onDividerPointerDown(ev) {
  if (ev.pointerType === 'mouse' && ev.button !== 0) return
  const host = bodyEl.value
  if (!host) return
  _splitDrag = host.getBoundingClientRect()
  window.addEventListener('pointermove', onDividerPointerMove)
  window.addEventListener('pointerup', onDividerPointerUp)
  ev.preventDefault()
}

function onDividerPointerMove(ev) {
  if (!_splitDrag) return
  const min = 200
  const max = Math.max(min, _splitDrag.width - 260)
  splitPx.value = Math.round(Math.min(max, Math.max(min, ev.clientX - _splitDrag.left)))
}

function onDividerPointerUp() {
  if (!_splitDrag) return
  _splitDrag = null
  window.removeEventListener('pointermove', onDividerPointerMove)
  window.removeEventListener('pointerup', onDividerPointerUp)
  try {
    if (splitPx.value) window.localStorage.setItem(SPLIT_LS_KEY, String(splitPx.value))
  } catch { /* ignore */ }
}
const severityOptions = [
  { value: '', label: 'All' },
  { value: 'error', label: 'Critical' },
  { value: 'warning', label: 'Warning' },
  { value: 'info', label: 'Info' },
]
const evidenceOptions = [
  { value: '', label: 'All' },
  { value: 'direct', label: 'Direct' },
  { value: 'derived', label: 'Derived' },
  { value: 'estimated', label: 'Estimated' },
]
const sortOptions = SORT_KEYS.map(k => ({ value: k, label: SORT_LABELS[k] || k }))
const activeQueue = ref(QUEUE_OPEN)
const triageState = ref(normalizeTriageState(props.triageState))

watch(() => props.triageState, (v) => {
  triageState.value = normalizeTriageState(v)
})

function commitTriage(next) {
  triageState.value = normalizeTriageState(next)
  emit('update:triageState', triageState.value)
}

const queueTabs = [
  { id: QUEUE_OPEN, label: 'Open' },
  { id: QUEUE_DONE, label: 'Done' },
  { id: QUEUE_DISMISSED, label: 'Dismissed' },
]

const facets = computed(() => findingFilterFacets(props.findings))
const categoryOptions = computed(() => [
  { value: '', label: 'All' },
  ...facets.value.categories.map(c => ({
    value: c,
    label: c.charAt(0).toUpperCase() + c.slice(1),
  })),
])

const filteredBase = computed(() => filterFindingsTriage(props.findings, {
  severity: filterSeverity.value,
  evidenceStrength: filterEvidence.value,
  category: filterCategory.value,
  sortBy: sortBy.value,
}))

const counts = computed(() => queueCounts(filteredBase.value, triageState.value))

const displayFindings = computed(() =>
  filterByQueue(filteredBase.value, triageState.value, { queue: activeQueue.value }))

const dashboard = computed(() =>
  analysisDashboard(props.findings, { qualityWarnings: props.qualityWarnings }))

const displayRows = computed(() =>
  groupFindingsByIncident(displayFindings.value, dashboard.value.clusters || [], {
    group: groupIncidents.value,
  }))

const selectedId = ref('')
const dialogEl = ref(null)
const dialogPos = ref(null)
let _drag = null

function clampDialogPos(x, y) {
  const el = dialogEl.value
  const w = el?.offsetWidth || 0
  const h = el?.offsetHeight || 0
  const pad = 8
  const maxX = Math.max(pad, window.innerWidth - w - pad)
  const maxY = Math.max(pad, window.innerHeight - h - pad)
  return {
    x: Math.min(Math.max(pad, x), maxX),
    y: Math.min(Math.max(pad, y), maxY),
  }
}

const dialogStyle = computed(() => {
  if (!dialogPos.value) return {}
  return {
    position: 'fixed',
    left: `${dialogPos.value.x}px`,
    top: `${dialogPos.value.y}px`,
    margin: '0',
  }
})

function onHeaderPointerDown(ev) {
  if (ev.pointerType === 'mouse' && ev.button !== 0) return
  if (ev.target.closest('button')) return
  const el = dialogEl.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  _drag = { dx: ev.clientX - rect.left, dy: ev.clientY - rect.top }
  dialogPos.value = { x: rect.left, y: rect.top }
  window.addEventListener('pointermove', onDialogPointerMove)
  window.addEventListener('pointerup', onDialogPointerUp)
  ev.preventDefault()
}

function onDialogPointerMove(ev) {
  if (!_drag) return
  dialogPos.value = clampDialogPos(ev.clientX - _drag.dx, ev.clientY - _drag.dy)
}

function onDialogPointerUp() {
  _drag = null
  window.removeEventListener('pointermove', onDialogPointerMove)
  window.removeEventListener('pointerup', onDialogPointerUp)
}

function clusterPrefix(f) {
  const id = String(f?.id || '')
  const title = String(f?.title || '')
  for (const inc of dashboard.value.clusters || []) {
    if ((inc.finding_ids || []).includes(id) && id) return `[${inc.id}] `
    if ((inc.findings || []).includes(title) && title) return `[${inc.id}] `
  }
  return ''
}

function severityGlyph(f) {
  const sev = String(f?.severity || '').toLowerCase()
  if (sev === 'error') return `${SEMANTIC_GLYPHS.error} `
  if (sev === 'warning' || sev === 'warn') return `${SEMANTIC_GLYPHS.warning} `
  if (f?.id === 'load_balance_ok') return `${SEMANTIC_GLYPHS.improved} `
  return ''
}

function dismissReason(f) {
  const fid = String(f?.id || '').trim()
  if (!fid) return ''
  return triageState.value.dismissed?.[fid] || ''
}

/** Faint one-line meta under a list row: category · strength · triage state. */
function rowMeta(f) {
  const fid = String(f?.id || '').trim()
  const bits = []
  if (f?.category) bits.push(String(f.category))
  if (f?.evidence_strength_label) bits.push(String(f.evidence_strength_label))
  if (triageState.value.dismissed?.[fid]) bits.push('dismissed')
  else if ((triageState.value.reviewed || []).includes(fid)) bits.push('done')
  return bits.join(' · ')
}

function toggleIncident(cid) {
  const id = String(cid || '')
  if (!id) return
  collapsedIncidents.value = {
    ...collapsedIncidents.value,
    [id]: !collapsedIncidents.value[id],
  }
}

const askAiOpen = ref(false)
const moreOpen = ref(false)
const askAiBtn = ref(null)
const moreBtn = ref(null)
const askAiMenuEl = ref(null)
const moreMenuEl = ref(null)
const askAiMenuStyle = ref({})
const moreMenuStyle = ref({})
const explainLevels = EXPLAIN_LEVELS.map(id => ({
  id,
  label: `${id.charAt(0).toUpperCase()}${id.slice(1)}`,
}))

const selectedFinding = computed(() => {
  const id = selectedId.value
  const items = displayFindings.value
  if (!id) return items[0] || null
  return items.find(f => (f.id || '') === id) || items[0] || null
})

watch(displayFindings, (items) => {
  const id = selectedId.value
  if (id && items.some(f => (f.id || '') === id)) return
  selectedId.value = items[0]?.id || ''
}, { immediate: true })

// Surface the selected finding so the shared AI context builder can carry it
// (Step 2.3: one context path — selected finding travels with Scope/Filters).
watch(selectedId, (v) => emit('update:selectedId', String(v || '')), { immediate: true })

const selectedStatus = computed(() =>
  findingQueueStatus(selectedFinding.value?.id || '', triageState.value))
const isDone = computed(() =>
  (triageState.value.reviewed || []).includes(String(selectedFinding.value?.id || '')))
const isDismissed = computed(() => selectedStatus.value === QUEUE_DISMISSED)

function toggleDone() {
  const f = selectedFinding.value
  if (!f?.id) return
  const act = isDone.value ? 'unreviewed' : 'done'
  commitTriage(applyTriageAction(triageState.value, f.id, act))
}

function toggleDismiss() {
  const f = selectedFinding.value
  if (!f?.id) return
  if (isDismissed.value) {
    commitTriage(applyTriageAction(triageState.value, f.id, 'restore'))
    return
  }
  const reason = window.prompt('Dismiss reason (short):', 'Not relevant')
  if (reason == null) return
  commitTriage(applyTriageAction(triageState.value, f.id, 'dismiss', {
    reason: String(reason).trim() || 'Dismissed',
  }))
}

function addToInvestigation() {
  const f = selectedFinding.value
  if (!f?.id) return
  emit('add-to-investigation', f)
}

const scopeHint = computed(() => {
  const f = selectedFinding.value
  if (!f) return 'Select a finding to recommend a cursor window.'
  const title = String(f.title || 'Finding').trim()
  const scope = bestFindingScope(f, props.uxEvents, props.timeMin, props.timeMax)
  if (scope?.reason) return `Recommended scope: ${scope.reason}`
  return `Recommended scope: cover ${title} (activation + waits).`
})

function applyScope() {
  const f = selectedFinding.value
  if (f) emit('apply-scope', f)
}

function showEvidence() {
  const f = selectedFinding.value
  if (f) emit('show-evidence', f)
}

const statisticsSectionId = computed(() => {
  const f = selectedFinding.value
  return (f && FINDING_SECTION_MAP[f.id || '']) || null
})

/**
 * Step 1.2 — "Open Statistics" replaces the old "Investigate" action.
 * It opens the related Statistics section only. It does not change Scope,
 * Filters, or "Limit to C1–Cn"; the recommended cursor window stays a
 * suggestion the user applies explicitly via "Apply cursors".
 */
function openStatistics() {
  const f = selectedFinding.value
  const sectionId = statisticsSectionId.value
  if (!f || !sectionId) return
  emit('open-statistics', { finding: f, sectionId })
}

function placeMenu(btn, styleRef) {
  if (!btn) return
  const r = btn.getBoundingClientRect()
  const gap = 4
  const spaceAbove = r.top
  const spaceBelow = window.innerHeight - r.bottom
  if (spaceAbove >= spaceBelow) {
    styleRef.value = {
      position: 'fixed',
      left: `${Math.max(8, r.left)}px`,
      bottom: `${window.innerHeight - r.top + gap}px`,
      zIndex: 10100,
    }
  } else {
    styleRef.value = {
      position: 'fixed',
      left: `${Math.max(8, r.left)}px`,
      top: `${r.bottom + gap}px`,
      zIndex: 10100,
    }
  }
}

function toggleAskAi() {
  moreOpen.value = false
  askAiOpen.value = !askAiOpen.value
  if (askAiOpen.value) nextTick(() => placeMenu(askAiBtn.value, askAiMenuStyle))
}

function toggleMore() {
  askAiOpen.value = false
  moreOpen.value = !moreOpen.value
  if (moreOpen.value) nextTick(() => placeMenu(moreBtn.value, moreMenuStyle))
}

function onDocMouseDown(ev) {
  const t = ev.target
  if (askAiOpen.value) {
    if (!askAiBtn.value?.contains(t) && !askAiMenuEl.value?.contains(t)) askAiOpen.value = false
  }
  if (moreOpen.value) {
    if (!moreBtn.value?.contains(t) && !moreMenuEl.value?.contains(t)) moreOpen.value = false
  }
}

function onDocKeyDown(ev) {
  if (ev.key !== 'Escape') return
  if (askAiOpen.value || moreOpen.value) {
    askAiOpen.value = false
    moreOpen.value = false
    ev.preventDefault()
  }
}

onMounted(() => {
  document.addEventListener('mousedown', onDocMouseDown)
  document.addEventListener('keydown', onDocKeyDown)
})

onUnmounted(() => {
  document.removeEventListener('mousedown', onDocMouseDown)
  document.removeEventListener('keydown', onDocKeyDown)
  onDialogPointerUp()
  onDividerPointerUp()
})

function askAi(payload) {
  askAiOpen.value = false
  emit('query-ai', payload)
}

function explainFinding(level) {
  askAiOpen.value = false
  emit('query-ai', {
    template: 'explain_finding',
    findingId: selectedId.value || selectedFinding.value?.id || '',
    level,
  })
}

function _stamp() {
  const d = new Date()
  const p = n => String(n).padStart(2, '0')
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`
}

function saveAsText() {
  const text = formatAnalysisFindingsText(props.findings, props.scopeLabel, {
    triageState: triageState.value,
  })
  const blob = new Blob([text], { type: 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `analysis-findings-${_stamp()}.txt`
  a.click()
  URL.revokeObjectURL(url)
}

function moreAction(kind) {
  if (kind === 'export-evidence-pack' && props.contextStale) return
  moreOpen.value = false
  if (kind === 'save-recipe') emit('save-recipe')
  else if (kind === 'save-story') emit('save-story')
  else if (kind === 'save-text') saveAsText()
  else if (kind === 'export-evidence-pack') emit('export-evidence-pack')
}
</script>

<style scoped>
/* Non-modal floating tool window — Timeline remains clickable (Desktop Tool parity). */
.analysis-tool-host {
  position: fixed;
  inset: 0;
  z-index: 1200;
  background: transparent;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-5);
  pointer-events: none;
}
.analysis-tool-host-free {
  display: block;
  padding: 0;
}

.analysis-dialog {
  pointer-events: auto;
  width: min(960px, calc(100vw - 24px));
  /* Fixed height so switching to an empty Done/Case/Dismissed queue doesn't
     shrink the window to fit the "No findings" placeholder. */
  height: min(92vh, 900px);
  max-height: min(92vh, 900px);
  display: flex;
  flex-direction: column;
  background: var(--panel-bg);
  border: 1px solid var(--app-border-soft, var(--border));
  border-radius: var(--app-r-xl);
  box-shadow:
    0 32px 80px -16px rgba(0, 0, 0, 0.5),
    0 0 0 1px color-mix(in srgb, var(--fg) 6%, transparent);
  overflow: hidden;
  color: var(--fg);
  animation: af-pop 0.18s cubic-bezier(0.32, 0.72, 0, 1);
}
@keyframes af-pop {
  from { opacity: 0; transform: translateY(10px) scale(0.985); }
  to   { opacity: 1; transform: none; }
}

.analysis-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
  border-bottom: 1px solid var(--border);
  flex: 0 0 auto;
  cursor: grab;
  user-select: none;
}
.analysis-header:active {
  cursor: grabbing;
}

.analysis-dialog :deep(.analysis-context-strip) {
  flex: 0 0 auto;
}

.analysis-title {
  font-size: var(--type-xl);
  font-weight: 700;
}

/* Segmented control on a sunk track — no accent fill (matches the app's
   other pill groups; the old accent-tinted pills read as 3 separate toggles). */
.analysis-queue {
  display: inline-flex;
  gap: var(--sp-0h);
  margin: var(--sp-2) var(--sp-3) 0;
  padding: var(--sp-0h);
  flex: 0 0 auto;
  align-self: flex-start;
  background: var(--app-surface-2, var(--bg));
  border: 1px solid var(--app-border-soft, var(--border));
  border-radius: var(--app-r-lg);
}

.analysis-queue-btn {
  border: none;
  background: transparent;
  color: var(--fg-dim);
  border-radius: var(--app-r-md);
  padding: var(--sp-1) var(--sp-3);
  font-size: var(--type-meta);
  cursor: pointer;
  font-variant-numeric: tabular-nums;
}

.analysis-queue-btn.active {
  color: var(--fg);
  background: var(--panel-bg);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.18);
}

.analysis-queue-btn:hover:not(.active) {
  color: var(--fg);
  background: color-mix(in srgb, var(--fg) 6%, transparent);
}

.analysis-filters {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2) var(--sp-2h);
  padding: var(--sp-2) var(--sp-3) var(--sp-2h);
  font-size: var(--type-meta);
  flex: 0 0 auto;
  align-items: center;
}
.analysis-filter-field {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  color: var(--fg-dim);
}
.analysis-filter-label {
  flex: 0 0 auto;
  color: var(--fg-dim);
  font-size: var(--type-meta);
}
/* Match Toolbar DomSelect (tb-zoom-preset): compact 24px chrome. */
.analysis-filter-select {
  width: auto;
  min-width: 88px;
  max-width: 120px;
  height: 24px;
  margin: 0;
  padding: 1px var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--app-r-sm);
  background: var(--panel-bg, var(--bg));
  color: var(--fg);
  font-size: var(--type-meta);
  box-sizing: border-box;
}
.analysis-filters :deep(.dom-select-trigger) {
  min-height: 0;
  height: 100%;
  gap: var(--sp-1);
}
.analysis-filters :deep(.dom-select-chevron) {
  width: 10px;
  height: 10px;
}
.analysis-filter-select-sort {
  min-width: 118px;
  max-width: 148px;
}
.analysis-filter-check {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  color: var(--fg-dim);
  font-size: var(--type-meta);
  cursor: pointer;
  user-select: none;
}
.finding-strength {
  font-size: var(--type-micro);
  opacity: 0.85;
  font-weight: 600;
}
.analysis-incident-header {
  list-style: none;
  margin: var(--sp-2) 0 var(--sp-1);
  padding: var(--sp-1h) var(--sp-2h);
  border-radius: var(--app-r-md);
  background: var(--app-surface-2, color-mix(in srgb, var(--fg) 5%, transparent));
  border: 1px solid var(--app-border-soft, var(--border));
  color: var(--fg);
  font-weight: 600;
  font-size: var(--type-body);
  cursor: pointer;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.analysis-incident-header .incident-toggle {
  width: 1em;
  opacity: 0.8;
}
.analysis-incident-header .incident-count {
  margin-left: auto;
  font-weight: 500;
  color: var(--fg-dim);
  font-size: var(--type-meta);
}
.analysis-list li.in-incident {
  margin-left: var(--sp-2h);
  border-left: 2px solid var(--app-border-soft, var(--border));
}
.finding-check-next {
  font-size: var(--type-meta);
  opacity: 0.9;
  margin-top: var(--sp-1);
}
.finding-dismiss-reason {
  margin-top: var(--sp-1);
  font-size: var(--type-meta);
  color: var(--fg-dim);
  font-style: italic;
}
/* ---- Master / detail split ------------------------------------------ */
.analysis-body {
  flex: 1 1 auto;
  display: flex;
  align-items: stretch;
  min-height: 0;
  border-top: 1px solid var(--border);
}

.analysis-list {
  flex: 0 0 34%;
  min-width: 200px;
  max-width: 70%;
  margin: 0;
  padding: var(--sp-1h);
  list-style: none;
  overflow-y: auto;
  min-height: 0;
}

/* draggable master/detail divider — same style as App.vue .panel-resizer:
   8px transparent hit target, thin 2px accent bar shown on hover only */
.analysis-divider {
  flex: 0 0 8px;
  align-self: stretch;
  position: relative;
  cursor: col-resize;
  background: transparent;
}

.analysis-divider::before {
  content: '';
  position: absolute;
  top: 0;
  bottom: 0;
  left: 3px;
  width: 2px;
  background: transparent;
  transition: background 0.12s ease;
}

.analysis-divider:hover::before {
  background: color-mix(in srgb, var(--accent) 50%, var(--border));
}

.analysis-list li {
  margin: 1px 0;
  line-height: 1.35;
  font-size: var(--type-lg);
  cursor: pointer;
  border-radius: var(--app-r-sm);
  padding: var(--sp-1h) var(--sp-2);
}

/* Severity rides a 2px edge stripe, not the title colour — keeps list scanning
   calm while still flagging critical / warning / ok rows. */
.analysis-list li.analysis-row {
  position: relative;
  padding-left: var(--sp-3);
}

.analysis-list li.analysis-row::before {
  content: "";
  position: absolute;
  left: 2px;
  top: 6px;
  bottom: 6px;
  width: 2px;
  border-radius: var(--app-r-xs);
  background: transparent;
}

.analysis-list li.analysis-row.sev-warning::before { background: var(--analysis-warn); }
.analysis-list li.analysis-row.sev-error::before { background: var(--analysis-err); }
.analysis-list li.analysis-row.sev-ok::before { background: var(--analysis-ok); }

.analysis-list li.analysis-row:hover:not(.selected) {
  background: color-mix(in srgb, var(--fg) 5%, transparent);
}

.analysis-list li.selected {
  background: var(--app-sel-bg, color-mix(in srgb, var(--accent) 12%, transparent));
  box-shadow: inset 3px 0 0 var(--accent);
}

.analysis-list li.analysis-row .finding-title {
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.finding-meta {
  font-size: var(--type-meta);
  color: var(--fg-dim);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Row titles stay in the normal text colour; severity is the edge stripe above. */
.analysis-list li.analysis-row .finding-title { color: var(--fg); }

.analysis-empty {
  font-size: var(--type-lg);
  color: var(--fg-dim);
  padding: var(--sp-3);
}

.analysis-detail {
  flex: 1 1 0;
  overflow-y: auto;
  min-height: 0;
  min-width: 0;
  padding: var(--sp-3) var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.analysis-detail-empty {
  color: var(--fg-dim);
  font-size: var(--type-lg);
  text-align: center;
  padding-top: var(--sp-6);
}

.analysis-detail-title {
  font-weight: 700;
  font-size: var(--type-xl);
  color: var(--fg);
  padding-left: var(--sp-2h);
  border-left: 2px solid var(--app-border-soft, var(--border));
}
/* Warning / critical titles read in the normal colour — the edge stripe carries
   severity. The "all clear" state keeps a calm green as positive reinforcement. */
.analysis-detail-title.sev-warning { border-left-color: var(--analysis-warn); }
.analysis-detail-title.sev-error { border-left-color: var(--analysis-err); }
.analysis-detail-title.sev-ok {
  border-left-color: var(--analysis-ok);
  color: var(--analysis-ok);
}

.analysis-detail-body {
  line-height: 1.5;
  font-size: var(--type-lg);
  color: var(--fg);
}

.analysis-detail-meta {
  font-size: var(--type-body);
  color: var(--fg-dim);
  line-height: 1.4;
}
.analysis-detail-meta.mono { font-family: monospace; }
.analysis-detail-meta.italic { font-style: italic; }

.analysis-detail-checknext {
  font-size: var(--type-body);
  line-height: 1.4;
  color: var(--fg);
  padding-left: var(--sp-2h);
  border-left: 2px solid var(--app-border-soft, var(--border));
}

.analysis-detail-rule {
  border: none;
  border-top: 1px solid var(--border);
  margin: var(--sp-1) 0;
}

.analysis-detail-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.analysis-scope-text {
  width: 100%;
  font-size: var(--type-body);
  color: var(--fg-dim);
  line-height: 1.4;
}

.analysis-footer {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2h) var(--sp-4) var(--sp-3);
  border-top: 1px solid var(--border);
  flex: 0 0 auto;
}

.analysis-footer-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
}

.analysis-footer-spacer {
  flex: 1 1 auto;
}

.analysis-menu-wrap {
  position: relative;
  flex: 0 0 auto;
}

.analysis-popup-menu {
  min-width: 180px;
  padding: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--app-r-md);
  background: var(--panel-bg);
  color: var(--fg);
  box-shadow: 0 8px 20px rgba(0, 0, 0, 0.35);
  z-index: 12100;
}

.analysis-popup-group {
  border-top: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  margin: var(--sp-1) 0;
  padding: var(--sp-1) 0;
}

.analysis-popup-label {
  padding: var(--sp-1) var(--sp-2h);
  font-size: var(--type-micro);
  letter-spacing: 0.4px;
  color: var(--fg-dim);
  text-transform: uppercase;
}

.analysis-popup-item {
  display: block;
  width: 100%;
  border: none;
  background: transparent;
  color: var(--fg);
  border-radius: var(--app-r-sm);
  padding: var(--sp-1h) var(--sp-2h);
  font-size: var(--type-body);
  text-align: left;
  cursor: pointer;
}

.analysis-popup-item:hover {
  background: var(--tb-btn-hover);
}

.analysis-popup-item:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.analysis-popup-item:disabled:hover {
  background: transparent;
}

.analysis-btn {
  border: 1px solid var(--border);
  background: transparent;
  color: var(--fg);
  border-radius: var(--app-r-md);
  padding: var(--sp-2) var(--sp-4);
  font-size: var(--type-body);
  cursor: pointer;
  min-height: 34px;
  white-space: nowrap;
  flex: 0 0 auto;
}

.analysis-btn:hover {
  background: var(--tb-btn-hover);
}

.analysis-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.analysis-btn-primary {
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}
</style>
