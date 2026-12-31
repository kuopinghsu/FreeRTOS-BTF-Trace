<template>
  <div class="cursor-panel">
    <div
      v-if="validCursors.length > 0"
      class="cursor-list"
    >
      <div
        v-for="(cur, idx) in cursors"
        :key="idx"
        class="cursor-row"
      >
        <template v-if="cur !== null">
          <span
            class="cursor-badge"
            :style="{ background: palette[idx] }"
          >C{{ idx + 1 }}</span>
          <span
            class="cursor-time clickable"
            title="Jump to cursor"
            @click="emit('jumpToCursor', cur)"
          >{{ formatTime(cur, timeScale, timeDecimals) }}</span>
          <button
            class="cursor-del"
            title="Remove cursor"
            @click="emit('deleteCursor', idx)"
          >
            ×
          </button>
        </template>
        <span
          v-else
          class="cursor-empty"
        >–</span>
      </div>

      <template v-if="deltas.length > 0">
        <div class="delta-sep" />
        <div
          v-for="(d, idx) in deltas"
          :key="'d' + idx"
          class="delta-row"
        >
          <span class="delta-label">Δ{{ d.index }}</span>
          <span class="delta-value">{{ formatTime(d.delta, timeScale, timeDecimals) }}</span>
          <span class="delta-freq">({{ d.freq }})</span>
        </div>
      </template>
    </div>
    <div
      v-else
      class="cursor-empty-msg"
    >
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
        aria-hidden="true"
      ><path d="M12 3v4M12 17v4M3 12h4M17 12h4" /><circle
        cx="12"
        cy="12"
        r="3"
      /></svg>
      <span>Click the timeline to place a cursor. Add a second to measure a range.</span>
    </div>

    <div
      v-if="comparisonRows.length > 0"
      class="comparison-block"
    >
      <div class="comparison-title">
        Task at cursor
      </div>
      <CoreFilterChips
        v-if="(trace?.coreNames?.length ?? 0) > 1"
        class="cursor-core-filter"
        label="Cores"
        label-title="Same Core Filter as the Legend — also filters the timeline"
        :core-names="trace.coreNames"
        :core-filter-keys="coreFilterKeys"
        @core-filter-change="emit('coreFilterChange', $event)"
      />
      <table class="comparison-table">
        <thead>
          <tr>
            <th>#</th>
            <th>Time</th>
            <th>Task</th>
            <th>Δ {{ comparisonRows[0].label }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in comparisonRows"
            :key="row.label"
            class="comparison-row"
            @click="emit('jumpToCursor', row.ns)"
          >
            <td>{{ row.label }}</td>
            <td>{{ row.time }}</td>
            <td class="task-cell">
              {{ row.task }}
            </td>
            <td>{{ row.delta }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="cursor-actions">
      <button
        class="action-btn"
        :disabled="validCursors.length === 0"
        title="Clear all cursors"
        @click="emit('clearAll')"
      >
        Clear All
      </button>
    </div>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { formatTime } from '../utils/timeFormat.js'
import { cursorColors } from '../utils/cursorColors.js'
import { cursorComparisonRows, cursorSortedPlaced, cursorDeltaSegments } from '../utils/cursorAnalysis.js'
import CoreFilterChips from './CoreFilterChips.vue'

const props = defineProps({
  cursors:      { type: Array, required: true },
  trace:        { type: Object, default: null },
  timeScale:    { type: String, default: 'ns' },
  timeDecimals: { type: Number, default: 3 },
  darkMode:     { type: Boolean, default: true },
  /** Shared with the Legend Core Filter (App `timelineOptions.coreFilterKeys`).
   *  null / empty = every core. */
  coreFilterKeys: { type: Array, default: null },
})

const emit = defineEmits(['deleteCursor', 'jumpToCursor', 'clearAll', 'coreFilterChange'])

const validCursors = computed(() => props.cursors.filter(c => c !== null))
const palette = computed(() => cursorColors(props.darkMode))

const comparisonRows = computed(() => {
  if (!props.trace) return []
  return cursorComparisonRows(
    props.trace, props.cursors, props.timeScale, props.coreFilterKeys, props.timeDecimals)
})

const deltas = computed(() => {
  const sorted = cursorSortedPlaced(props.cursors)
  return cursorDeltaSegments(sorted, props.timeScale, props.timeDecimals)
})
</script>

<style scoped>
.cursor-panel {
  display: flex;
  flex-direction: column;
  font-family: var(--font-ui, inherit);
  font-size: var(--type-meta, 11px);
}

.cursor-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: var(--sp-2);
}

.cursor-empty-msg {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-2);
  padding: var(--sp-3);
  color: var(--fg-dim);
  font-size: var(--type-meta, 11px);
  line-height: 1.45;
}
.cursor-empty-msg svg {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
  margin-top: 1px;
  opacity: 0.7;
}

.cursor-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1h) var(--sp-1h);
  border-radius: var(--app-r-md, 6px);
}
.cursor-row:hover {
  background: var(--app-hover-bg, rgba(127,127,127,0.08));
}

.cursor-time.clickable {
  cursor: pointer;
  opacity: 0.9;
}
.cursor-time.clickable:hover {
  opacity: 1;
  color: var(--accent, #4a9eff);
}

.cursor-del {
  margin-left: auto;
  background: transparent;
  border: none;
  cursor: pointer;
  color: var(--fg-dim);
  font-size: var(--type-xl);
  line-height: 1;
  padding: 0 var(--sp-1);
  border-radius: var(--app-r-sm);
  opacity: 0;
}
.cursor-row:hover .cursor-del { opacity: 0.7; }
.cursor-del:hover {
  color: var(--semantic-error, #FF5555);
  opacity: 1;
  background: var(--tb-btn-hover);
}

.cursor-badge {
  color: #000;
  padding: 1px var(--sp-1h);
  border-radius: var(--app-r-sm);
  font-weight: 700;
  font-size: var(--type-micro);
  min-width: 24px;
  text-align: center;
}

.cursor-time {
  color: var(--fg);
  font-family: var(--font-mono, monospace);
  font-variant-numeric: tabular-nums;
}

.cursor-empty {
  color: var(--fg-dim);
  opacity: 0.4;
}

.delta-sep {
  height: 1px;
  background: var(--border);
  margin: var(--sp-1) 0;
}

.delta-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  color: var(--fg-dim);
  font-family: var(--font-mono, monospace);
  font-variant-numeric: tabular-nums;
  padding: var(--sp-0h) var(--sp-1h);
}

.delta-label {
  opacity: 0.7;
  min-width: 48px;
}

.delta-value {
  color: var(--fg);
  font-weight: 500;
}

.delta-freq {
  color: var(--fg-dim);
  font-size: var(--type-micro);
}

.comparison-block {
  padding: var(--sp-1h) var(--sp-2) var(--sp-1);
  border-top: 1px solid var(--border);
}
.comparison-title {
  font-size: var(--type-micro);
  font-weight: 600;
  color: var(--fg-dim);
  margin-bottom: var(--sp-1);
  padding: 0 var(--sp-1);
}

.cursor-core-filter {
  padding: var(--sp-0h) var(--sp-1) var(--sp-1h);
}

.comparison-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--type-micro);
}
.comparison-table th {
  text-align: left;
  color: var(--fg-dim);
  font-weight: 500;
  padding: var(--sp-0h) var(--sp-1);
  border-bottom: 1px solid var(--border);
}
.comparison-row {
  cursor: pointer;
}
.comparison-row:hover {
  background: var(--tb-btn-hover);
}
.comparison-table td {
  padding: var(--sp-1) var(--sp-1);
  vertical-align: top;
}
.task-cell {
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cursor-actions {
  padding: var(--sp-2);
  border-top: 1px solid var(--app-border-soft, var(--border));
}

.action-btn {
  font-family: var(--font-ui, inherit);
  font-size: var(--type-meta, 11px);
  padding: var(--sp-1) var(--sp-2h);
  border: 1px solid var(--border);
  border-radius: var(--app-r-md, 6px);
  background: transparent;
  color: var(--fg);
  cursor: pointer;
}
.action-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover);
  border-color: var(--app-accent-line, var(--accent));
}
.action-btn:disabled {
  color: var(--fg-dim);
  opacity: 0.4;
  cursor: default;
}
</style>
