<template>
  <div
    ref="rowEl"
    class="column-header-row"
    :style="{ height: headerH + 'px' }"
  >
    <div
      class="ruler-corner"
      :style="{ width: RULER_W + 'px' }"
    />
    <div class="headers-body">
      <div
        class="headers-scroll"
        :style="headersScrollStyle"
      >
        <div
          v-for="col in visibleCols"
          :key="col.key"
          class="col-header"
          :class="colClass(col)"
          :style="colHeaderStyle(col)"
          @click="onColClick(col)"
          @mouseenter="onColHover(col, true)"
          @mouseleave="onColHover(col, false)"
        >
          <span
            v-if="col.type === 'core'"
            class="expand-arrow"
          >{{ expanded.has(col.key) ? '▼' : '▶' }}</span>
          <span
            v-if="col.isExpandable"
            class="expand-arrow"
          >{{ col.isExpanded ? '▼' : '▶' }}</span>
          <span
            v-if="col.type === 'task' || col.type === 'core-task'"
            class="task-swatch"
            :style="{ background: col.color }"
          />
          <span
            v-else-if="col.type === 'interval'"
            class="task-swatch interval-swatch"
            :style="{ background: col.color }"
          />
          <span
            class="col-label"
            :style="labelStyle(col)"
            :title="col.type === 'sti' ? col.key : col.label"
          >{{ col.type === 'sti' ? (tagAlias(col.key, tagRepresentations) || col.label) : col.label }}</span>
          <TagFormatControl
            v-if="col.type === 'sti' && col.isExpandable"
            class="tag-representation-select"
            :value="tagRepresentations[col.key]"
            :channel="col.key"
            :trace="trace"

            :aria-label="`Data representation for ${col.label}`"
            @click.stop
            @keydown.stop
            @change="emit('tagRepresentationChange', col.key, $event)"
          />
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { tagAlias } from '../utils/tagAnalysis.js'
import TagFormatControl from './TagFormatControl.vue'
import { computed, ref } from 'vue'
import { colBandWidth, visibleColumnIndexRange, RULER_W } from '../renderer/TimelineRenderer.js'
import { taskMergeKey } from '../utils/colors.js'
import { stripeClassForBand } from '../utils/timelineStripes.js'

const LABEL_TOP = 16
const LABEL_BOTTOM = 8

const props = defineProps({
  columnLayout: { type: Object, default: null },
  scrollX:      { type: Number, default: 0 },
  canvasW:      { type: Number, default: 800 },
  headerH:      { type: Number, default: 160 },
  highlightKey: { type: [String, null], default: null },
  expanded:     { type: Object, default: () => new Set() },
  tagRepresentations: { type: Object, default: () => ({}) },
  trace: { type: Object, default: null },
})

const emit = defineEmits(['expandToggle', 'stiExpandToggle', 'highlightChange', 'highlightClick', 'tagRepresentationChange'])


const totalWidth = computed(() => props.columnLayout?.totalWidth ?? 0)
const bodyWidth = computed(() => Math.max(0, totalWidth.value - RULER_W))

const labelTrackH = computed(() => Math.max(20, props.headerH - LABEL_TOP - LABEL_BOTTOM))

const visibleCols = computed(() => {
  const cols = props.columnLayout?.cols
  if (!cols?.length) return []
  const { i0, i1 } = visibleColumnIndexRange(
    cols, props.scrollX || 0, props.canvasW, 3, RULER_W,
  )
  return cols.slice(i0, i1)
})

const headersScrollStyle = computed(() => ({
  width: `${bodyWidth.value}px`,
  height: `${props.headerH}px`,
  transform: `translateX(${-(props.scrollX || 0)}px)`,
}))

function colHeaderStyle(col) {
  const cw = colBandWidth(col)
  return {
    position: 'absolute',
    left: `${col.x - RULER_W}px`,
    top: 0,
    width: `${cw}px`,
    height: `${props.headerH}px`,
  }
}

function labelStyle(col) {
  const cw = colBandWidth(col)
  return {
    left: `${cw / 2}px`,
    top: `${LABEL_TOP}px`,
    maxHeight: `${labelTrackH.value}px`,
    maxWidth: `${Math.max(12, cw - 4)}px`,
  }
}

function colClass(col) {
  const key = taskRowKey(col)
  return {
    highlighted: props.highlightKey != null && props.highlightKey === key,
    'col-core': col.type === 'core',
    'col-sti': col.type === 'sti',
    'col-interval': col.type === 'interval',
    [stripeClassForBand(col, col.colIdx)]: true,
  }
}

function taskRowKey(col) {
  if (col.type === 'core-task') return taskMergeKey(col.taskKey)
  return col.key
}

function onColClick(col) {
  if (col.type === 'core') {
    emit('expandToggle', col.key)
    return
  }
  if (col.isExpandable) {
    emit('stiExpandToggle', col.key)
    return
  }
  const key = taskRowKey(col)
  if (col.type === 'task' || col.type === 'core-task') {
    emit('highlightClick', key)
  }
}

function onColHover(col, enter) {
  if (col.type === 'task' || col.type === 'core-task') {
    emit('highlightChange', enter ? taskRowKey(col) : null)
  }
}

const rowEl = ref(null)
defineExpose({ rowEl })

</script>

<style scoped>
.column-header-row {
  flex-shrink: 0;
  z-index: 10;
  display: flex;
  overflow: hidden;
  pointer-events: auto;
}

/* :deep() because TagFormatControl's template has two root nodes (DomSelect +
   a Teleport for the rename dialog), so Vue can't auto-attach this scoped
   component's data-v- id to "the" root — a bare `.tag-representation-select`
   selector would silently never match the rendered button. */
:deep(.tag-representation-select) {
  position: absolute;
  left: 2px;
  right: 2px;
  bottom: 2px;
  width: calc(100% - 4px);
  height: 20px;
  border: 1px solid var(--border);
  border-radius: var(--app-r-lg);
  background: var(--panel-bg);
  color: var(--fg);
  font-size: var(--type-micro);
}

.ruler-corner {
  flex-shrink: 0;
  background: var(--ruler-bg);
  border-right: 1px solid var(--border);
}

.headers-body {
  flex: 1 1 0;
  min-width: 0;
  height: 100%;
  overflow: hidden;
  position: relative;
  background: var(--panel-bg);
  border-bottom: 1px solid var(--border);
}

.headers-scroll {
  position: relative;
  will-change: transform;
}

.col-header {
  box-sizing: border-box;
  cursor: pointer;
  border-left: 1px solid var(--border);
  overflow: hidden;
}
.col-header.stripe-even { background: var(--row-even); }
.col-header.stripe-odd { background: var(--row-odd); }
.col-header.stripe-sti { background: var(--row-sti); }
.col-header.stripe-core { background: var(--row-core); }
.col-header.stripe-core-sub-even { background: var(--row-core-sub-even); }
.col-header.stripe-core-sub-odd { background: var(--row-core-sub-odd); }

.col-header:hover {
  background: var(--tb-btn-hover);
}

.col-header.highlighted {
  background: rgba(255, 255, 180, 0.12);
}

.col-header.highlighted .col-label {
  color: #ffd700;
  font-weight: bold;
}

.col-sti {
  color: #88aabb;
}

.col-interval {
  cursor: default;
}

.task-swatch {
  position: absolute;
  top: 4px;
  left: 50%;
  transform: translateX(-50%);
  width: 8px;
  height: 8px;
  border-radius: var(--app-r-xs);
  z-index: 1;
}

.interval-swatch {
  border-radius: var(--app-r-xs);
}

.expand-arrow {
  position: absolute;
  top: 3px;
  left: 2px;
  font-size: 8px;
  line-height: 1;
  opacity: 0.85;
  z-index: 1;
}

.col-label {
  position: absolute;
  transform: translateX(-50%);
  writing-mode: vertical-rl;
  text-orientation: mixed;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  font: 11px monospace;
  line-height: 1.15;
  color: var(--fg);
  letter-spacing: 0.02em;
}

.col-sti .col-label {
  color: #88aabb;
}
</style>

<style scoped>
:deep(.tag-representation-select .dom-select-trigger) {
  min-height: 20px;
  height: 20px;
  padding: 0 var(--sp-1h);
  border-radius: var(--app-r-lg);
  font-size: var(--type-micro);
}
</style>
