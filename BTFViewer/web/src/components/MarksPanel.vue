<template>
  <div class="marks-panel">
    <!-- Marks section -->
    <div class="marks-section">
      <div
        v-if="marks.length > 0"
        ref="listEl"
        class="mark-list"
      >
        <div
          v-for="m in marks"
          :key="m.id"
          class="mark-item"
          :class="{ selected: selectedId === m.id }"
          :data-mark-id="m.id"
          tabindex="0"
          @click="jumpTo(m)"
          @keydown.delete.stop="emit('deleteMark', m.id)"
        >
          <span
            class="mark-kind"
            :class="markKind(m)"
          >
            {{ KIND_BADGE[markKind(m)] }}
          </span>
          <span
            class="mark-time"
            :style="{ color: KIND_COLOR[markKind(m)] }"
            :title="m.type === 'measurement' ? `Measurement: ${fmt(m.ns)} → ${fmt(m.end)}` : null"
          >{{ m.type === 'measurement' ? `Δ ${fmt(m.end - m.ns)}` : fmt(m.ns) }}</span>
          <input
            class="mark-label"
            data-inline-edit
            placeholder="label…"
            :value="editingId === m.id ? editingLabel : m.label"
            @focus="editingId = m.id; editingLabel = m.label"
            @blur="onLabelBlur(m)"
            @input="editingLabel = $event.target.value"
            @keydown.enter.stop="isImeKey($event) || $event.target.blur()"
            @keydown.escape.stop="onLabelEscape($event, m)"
            @keydown.delete.stop
            @click.stop
          >
          <button
            class="mark-btn mark-del"
            title="Delete mark"
            @click.stop="emit('deleteMark', m.id)"
          >
            ×
          </button>
        </div>
      </div>
      <div
        v-else
        class="mark-empty"
      >
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          aria-hidden="true"
        ><path d="M6 3h12v18l-6-4-6 4z" /></svg>
        <span>{{ emptyStateMessage('noMarks') }}</span>
      </div>
    </div>

    <!-- Export / Import row -->
    <div class="marks-actions">
      <button
        class="action-btn"
        :disabled="marks.length === 0"
        title="Export Marks (bookmarks + annotations + measurements) as CSV"
        @click="exportCsv"
      >
        Export Marks
      </button>
      <button
        class="action-btn"
        title="Import Marks (bookmarks + annotations + measurements) from CSV"
        @click="triggerImport"
      >
        Import Marks
      </button>
      <button
        class="action-btn"
        :disabled="!hasBookmarks"
        title="Clear all bookmarks (Shift+B)"
        @click="emit('clearBookmarks')"
      >
        Clear B
      </button>
      <button
        class="action-btn"
        :disabled="!hasAnnotations"
        title="Clear all annotations (Shift+A)"
        @click="emit('clearAnnotations')"
      >
        Clear A
      </button>
      <button
        class="action-btn"
        :disabled="!hasMeasurements"
        title="Clear all measurements"
        @click="emit('clearMeasurements')"
      >
        Clear M
      </button>
      <button
        class="action-btn"
        title="Export portable session (cursors, marks, viewport)"
        @click="emit('exportSession')"
      >
        Session
      </button>
      <button
        class="action-btn"
        title="Import portable session JSON"
        @click="triggerSessionImport"
      >
        Import Session
      </button>
      <input
        ref="importInputEl"
        type="file"
        accept=".csv"
        style="display:none"
        @change="onImportFile"
      >
      <input
        ref="sessionImportEl"
        type="file"
        accept=".json,application/json"
        style="display:none"
        @change="onSessionImportFile"
      >
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, ref } from 'vue'
import { formatTime } from '../renderer/TimelineRenderer.js'
import { emptyStateMessage } from '../utils/emptyState.js'
import { markKind } from '../utils/marks.js'
import { isImeKey } from '../utils/imeKeys.js'
import { marksFromCsv, marksToCsv } from '../utils/marksCsv.js'

const KIND_BADGE = { bookmark: 'B', annotation: 'A', measurement: 'M' }
const KIND_COLOR = { bookmark: '#FFD700', annotation: '#FF8C00', measurement: '#FFB300' }

const props = defineProps({
  marks:        { type: Array, default: () => [] },
  timeScale:    { type: String, default: 'ns' },
  timeDecimals: { type: Number, default: 3 },
})

const emit = defineEmits([
  'deleteMark', 'jumpTo', 'jumpToMeasurement', 'updateLabel',
  'importMarks', 'clearBookmarks', 'clearAnnotations', 'clearMeasurements', 'selectMark',
  'exportSession', 'importSession',
])

const hasBookmarks = computed(() => props.marks.some(m => markKind(m) === 'bookmark'))
const hasAnnotations = computed(() => props.marks.some(m => m.type === 'annotation'))
const hasMeasurements = computed(() => props.marks.some(m => m.type === 'measurement'))

const selectedId    = ref(null)
const listEl          = ref(null)
const importInputEl = ref(null)
const sessionImportEl = ref(null)
const editingId     = ref(null)
const editingLabel  = ref('')

function onLabelEscape(e, mark) {
  if (isImeKey(e)) return
  editingLabel.value = mark.label
  e.target.blur()
}

function onLabelBlur(mark) {
  if (editingId.value === mark.id) {
    emit('updateLabel', { id: mark.id, label: editingLabel.value })
    editingId.value = null
  }
}

function jumpTo(mark) {
  if (mark.type === 'measurement') emit('jumpToMeasurement', mark)
  else emit('jumpTo', mark.ns)
  emit('selectMark', mark.id)
  selectedId.value = mark.id
}

function fmt(ns) {
  return formatTime(ns, props.timeScale, props.timeDecimals)
}

function exportCsv() {
  if (props.marks.length === 0) return
  const csv = marksToCsv(props.marks, props.timeScale, props.timeDecimals)
  const blob = new Blob([csv], { type: 'text/csv' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = 'marks.csv'
  a.click()
  URL.revokeObjectURL(url)
}

function triggerImport() {
  importInputEl.value?.click()
}

function triggerSessionImport() {
  sessionImportEl.value?.click()
}

function onSessionImportFile(e) {
  const file = e.target.files[0]
  if (!file) return
  emit('importSession', file)
  e.target.value = ''
}

function onImportFile(e) {
  const file = e.target.files[0]
  if (!file) return
  const reader = new FileReader()
  reader.onload = (ev) => {
    emit('importMarks', marksFromCsv(ev.target.result, props.timeScale), file.name)
  }
  reader.readAsText(file)
  // Reset input so the same file can be re-imported
  e.target.value = ''
}

function focusAnnotation(markId) {
  if (markId == null) return
  selectedId.value = markId
  nextTick(() => {
    const el = listEl.value?.querySelector(`[data-mark-id="${markId}"]`)
    el?.scrollIntoView({ block: 'nearest' })
  })
}

defineExpose({ focusAnnotation })
</script>

<style scoped>
.marks-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
  font-family: var(--font-ui, inherit);
  font-size: var(--type-meta, 11px);
}

.marks-section {
  display: flex;
  flex-direction: column;
  flex: 1;
  overflow: hidden;
}

.mark-list {
  overflow-y: auto;
  flex: 1;
  padding: var(--sp-2);
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.mark-item {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1h) var(--sp-1h);
  border-radius: var(--app-r-md, 6px);
  cursor: pointer;
  transition: background 0.08s;
}

.mark-kind {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: var(--type-micro);
  font-weight: 700;
  color: #000;
  flex-shrink: 0;
}

.mark-kind.bookmark {
  background: #FFD700;
}

.mark-kind.annotation {
  background: #FF8C00;
}

.mark-kind.measurement {
  background: #FFB300;
}
.mark-item:hover {
  background: var(--app-hover-bg, var(--tb-btn-hover));
}
.mark-item.selected {
  background: var(--app-sel-bg, var(--tb-btn-active));
  box-shadow: inset 3px 0 0 var(--accent);
}

.mark-time {
  font-family: var(--font-mono, monospace);
  font-variant-numeric: tabular-nums;
  font-size: var(--type-micro);
  min-width: 68px;
  flex-shrink: 0;
}

.mark-label {
  flex: 1;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--app-r-sm);
  color: var(--fg);
  font-size: var(--type-meta, 11px);
  font-family: var(--font-ui, inherit);
  padding: var(--sp-0h) var(--sp-1h);
  min-width: 0;
}
.mark-label:hover {
  border-color: var(--app-border-soft, var(--border));
}
.mark-label:focus {
  border-color: var(--accent);
  outline: none;
  background: var(--bg);
}

.mark-btn {
  background: transparent;
  border: none;
  cursor: pointer;
  color: var(--fg-dim);
  padding: 1px var(--sp-1);
  border-radius: var(--app-r-md);
  font-size: var(--type-body, 13px);
  line-height: 1;
  flex-shrink: 0;
  opacity: 0;
}
.mark-item:hover .mark-btn,
.mark-item.selected .mark-btn { opacity: 0.7; }
.mark-btn:hover {
  background: var(--tb-btn-hover);
  color: var(--fg);
  opacity: 1;
}
.mark-del:hover {
  color: var(--semantic-error, #FF5555);
}

.mark-empty {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-2);
  padding: var(--sp-3);
  color: var(--fg-dim);
  font-size: var(--type-meta, 11px);
  line-height: 1.45;
}
.mark-empty svg {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
  margin-top: 1px;
  opacity: 0.7;
}
.mark-empty b { font-weight: 600; color: var(--fg); }

.marks-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border-top: 1px solid var(--app-border-soft, var(--border));
  flex-shrink: 0;
}

.action-btn {
  flex: 1 1 calc(33.333% - 4px);
  min-width: 4.5rem;
  padding: var(--sp-1) var(--sp-2);
  background: transparent;
  border: 1px solid var(--border);
  border-radius: var(--app-r-md, 6px);
  color: var(--fg-dim);
  cursor: pointer;
  font-family: var(--font-ui, inherit);
  font-size: var(--type-meta, 11px);
}
.action-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover);
  color: var(--fg);
  border-color: var(--app-accent-line, var(--accent));
}
.action-btn:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>
