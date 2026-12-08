<template>
  <div
    ref="colEl"
    class="label-column"
    :style="{ width: labelWidth + 'px' }"
  >
    <!-- Ruler placeholder row -->
    <div
      class="ruler-placeholder"
      :style="{ height: RULER_H + 'px' }"
    />

    <!-- Task / Core label rows (virtualised — only visible rows in DOM) -->
    <div class="labels-body">
      <div
        class="labels-scroll"
        :style="labelsScrollStyle"
      >
        <template
          v-for="row in visibleRows"
          :key="row.key"
        >
          <!-- Core header row -->
          <div
            v-if="row.type === 'core'"
            class="label-row label-core"
            :class="stripeClassForBand(row)"
            :style="labelRowStyle(row)"
            @click="toggleExpand(row.key)"
          >
            <span
              class="core-dot"
              :style="{ background: row.color }"
            />
            <span class="expand-arrow">{{ expanded.has(row.key) ? '▼' : '▶' }}</span>
            <span class="label-text">{{ row.label }}</span>
          </div>

          <!-- Core sub-task row -->
          <div
            v-else-if="row.type === 'core-task'"
            class="label-row label-core-task"
            :style="labelRowStyle(row)"
            :class="[stripeClassForBand(row), { highlighted: highlightKey === taskRowKey(row) }]"
            @mouseenter="emit('highlightChange', taskRowKey(row))"
            @mouseleave="emit('highlightChange', null)"
            @click="emit('highlightClick', taskRowKey(row))"
          >
            <span
              class="task-swatch"
              :style="{ background: row.color }"
            />
            <span class="label-text sub">{{ row.label }}</span>
          </div>

          <!-- Task row -->
          <div
            v-else-if="row.type === 'task'"
            class="label-row label-task"
            :style="labelRowStyle(row)"
            :class="[stripeClassForBand(row), { highlighted: highlightKey === row.key }]"
            @mouseenter="emit('highlightChange', row.key)"
            @mouseleave="emit('highlightChange', null)"
            @click="emit('highlightClick', row.key)"
          >
            <span
              class="task-swatch"
              :style="{ background: row.color }"
            />
            <span class="label-text">{{ row.label }}</span>
          </div>

          <!-- STI channel row (regular, non-tag) -->
          <div
            v-else-if="row.type === 'sti' && !row.isTag"
            class="label-row label-sti"
            :class="stripeClassForBand(row)"
            :style="labelRowStyle(row)"
          >
            <span class="sti-dot">◆</span>
            <span class="label-text sti">{{ row.label }}</span>
          </div>

          <!-- STI tag-event channel row (expandable waveform). Expanded, the
               row band is much taller (rowBandHeight -> stiWaveformH), so the
               format control drops to its own line below the label instead
               of staying inline and permanently eating into the label's
               available width (desktop equivalent: _StiLabelItem's format
               pill only reserves width from the label while collapsed). -->
          <div
            v-else-if="row.type === 'sti' && row.isTag"
            class="label-row label-sti label-sti-tag"
            :class="[stripeClassForBand(row), { 'label-sti-tag-expanded': row.isExpanded }]"
            :style="labelRowStyle(row)"
            @click="emit('stiExpandToggle', row.key)"
          >
            <div class="label-sti-tag-top">
              <span class="expand-arrow">{{ row.isExpanded ? '▼' : '▶' }}</span>
              <span class="sti-wave-icon">〰</span>
              <span
                class="label-text sti"
                :title="row.key"
              >{{ tagAlias(row.key, tagRepresentations) || row.label }}</span>
            </div>
            <TagFormatControl
              class="tag-representation-select"
              :class="{ 'tag-representation-select-expanded': row.isExpanded }"
              :value="tagRepresentations[row.key]"
              :channel="row.key"
              :trace="trace"

              :aria-label="`Data representation for ${row.label}`"
              @click.stop
              @keydown.stop
              @change="emit('tagRepresentationChange', row.key, $event)"
            />
          </div>

          <!-- Interval span row -->
          <div
            v-else-if="row.type === 'interval'"
            class="label-row label-interval"
            :class="stripeClassForBand(row)"
            :style="labelRowStyle(row)"
          >
            <span
              class="task-swatch interval-swatch"
              :style="{ background: row.color }"
            />
            <span class="label-text">{{ row.label }}</span>
          </div>
        </template>
      </div>
    </div>
  </div>
</template>

<script setup>
import { tagAlias } from '../utils/tagAnalysis.js'
import TagFormatControl from './TagFormatControl.vue'
import { computed, ref } from 'vue'
import { rowBandHeight, visibleRowIndexRange, orthRowBuffer, RULER_H } from '../renderer/TimelineRenderer.js'
import { getTimelineLayout } from '../utils/timelineLayout.js'
import { taskMergeKey } from '../utils/colors.js'
import { stripeClassForBand } from '../utils/timelineStripes.js'

function layout() {
  return getTimelineLayout()
}

const props = defineProps({
  trace:        { type: Object, default: null },
  labelWidth:   { type: Number, default: 160 },
  viewMode:     { type: String, default: 'task' },
  expanded:     { type: Object, default: () => new Set() },   // Set
  stiExpanded:  { type: Object, default: () => new Set() },   // Set of expanded tag-event STI channels
  tagRepresentations: { type: Object, default: () => ({}) },
  scrollY:      { type: Number, default: 0 },
  bodyH:        { type: Number, default: 400 },
  rowLayout:    { type: Object, default: null },
  highlightKey: { type: [String, null], default: null },
  showSti:      { type: Boolean, default: true },
  migratedOnlyFilter: { type: Boolean, default: false },
})

const emit = defineEmits(['expandToggle', 'highlightChange', 'highlightClick', 'stiExpandToggle', 'tagRepresentationChange'])


const colEl = ref(null)
defineExpose({ colEl })

const totalHeight = computed(() => props.rowLayout?.totalHeight ?? 0)

const visibleRows = computed(() => {
  const rows = props.rowLayout?.rows
  if (!rows?.length) return []
  const { i0, i1 } = visibleRowIndexRange(
    rows, props.scrollY, props.bodyH, Math.max(5, orthRowBuffer(rows.length)),
  )
  return rows.slice(i0, i1)
})

const labelsScrollStyle = computed(() => ({
  height: `${totalHeight.value}px`,
  transform: `translateY(${-props.scrollY}px)`,
}))

function labelRowStyle(row) {
  return {
    position: 'absolute',
    top: `${row.y}px`,
    left: 0,
    right: 0,
    height: `${rowBandHeight(row)}px`,
  }
}

function toggleExpand(coreName) {
  emit('expandToggle', coreName)
}

function taskRowKey(row) {
  return row.type === 'core-task' ? taskMergeKey(row.taskKey) : row.key
}
</script>

<style scoped>
.label-column {
  flex-shrink: 0;
  overflow: hidden;
  border-right: 1px solid var(--border);
  background: var(--panel-bg);
  display: flex;
  flex-direction: column;
  position: relative;
  z-index: 2;
}

.ruler-placeholder {
  flex-shrink: 0;
  border-bottom: 1px solid var(--border);
  background: var(--ruler-bg);
}

.labels-body {
  flex: 1 1 0;
  min-height: 0;
  overflow: hidden;
  position: relative;
}

.labels-scroll {
  position: relative;
  will-change: transform;
}

/* :deep() because TagFormatControl's template has two root nodes (DomSelect +
   a Teleport for the rename dialog), so Vue can't auto-attach this scoped
   component's data-v- id to "the" root — a bare `.tag-representation-select`
   selector would silently never match the rendered button. */
:deep(.tag-representation-select) {
  margin-left: auto;
  min-width: 0;
  max-width: 88px;
  height: 20px;
  border: 1px solid var(--border);
  border-radius: var(--app-r-lg);
  background: var(--panel-bg);
  color: var(--fg);
  font-size: var(--type-micro);
}
/* Expanded STI tag row: the control drops to its own line below the label
   (see .label-sti-tag-expanded below), so it no longer needs to hug the
   row's right edge or sit inline with the label text. */
:deep(.tag-representation-select-expanded) {
  align-self: flex-end;
}

.label-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  padding: 0 var(--sp-2);
  cursor: pointer;
  font-size: v-bind('layout().labelFontSize + "px"');
  color: var(--fg);
  transition: background 0.08s;
  box-sizing: border-box;
  overflow: hidden;
}
.label-row.stripe-even { background: var(--row-even); }
.label-row.stripe-odd { background: var(--row-odd); }
.label-row.stripe-sti { background: var(--row-sti); }
.label-row.stripe-core { background: var(--row-core); }
.label-row.stripe-core-sub-even { background: var(--row-core-sub-even); }
.label-row.stripe-core-sub-odd { background: var(--row-core-sub-odd); }
.label-row:hover {
  background: var(--tb-btn-hover);
}
.label-row.highlighted {
  background: rgba(255, 255, 180, 0.12);
}

.label-core {
  font-weight: 600;
  font-size: var(--type-body);
}

.label-core-task {
  padding-left: var(--sp-5);
}

.label-sti {
  cursor: default;
  opacity: 0.8;
}

.label-sti-tag {
  cursor: pointer;
  opacity: 1;
}

/* The icon+text group stays a single flex item so it keeps eliding against
   the row's available width in both the collapsed (inline) and expanded
   (stacked) layouts below. */
.label-sti-tag-top {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  min-width: 0;
  flex: 1;
}

/* Expanded: the row band grows tall (stiWaveformH) for the waveform chart,
   so stack the label on its own top line and drop the format control below
   it instead of leaving it inline, where it permanently ate into the
   label's width even though the tall row has plenty of room to spare. */
.label-sti-tag-expanded {
  flex-direction: column;
  align-items: stretch;
  justify-content: flex-start;
  gap: var(--sp-1);
  padding-top: var(--sp-1h);
  padding-bottom: var(--sp-1h);
}
/* Keep the top line's own height (icon + text) instead of growing to fill
   the tall row -- only the column's flex-direction changed, not how much
   vertical space the label line itself should claim. */
.label-sti-tag-expanded .label-sti-tag-top {
  flex: 0 0 auto;
}

.label-interval {
  cursor: default;
  opacity: 1;
}

.interval-swatch {
  border: 1px solid rgba(0, 0, 0, 0.35);
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.15);
}

.sti-wave-icon {
  font-size: var(--type-body);
  color: #5BC8FF;
  flex-shrink: 0;
}

.core-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
}

.expand-arrow {
  font-size: var(--type-micro);
  opacity: 0.6;
  flex-shrink: 0;
}

.task-swatch {
  width: 10px;
  height: 10px;
  border-radius: var(--app-r-xs);
  flex-shrink: 0;
}

.sti-dot {
  font-size: var(--type-micro);
  color: var(--accent);
  flex-shrink: 0;
}

.label-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
  font-family: monospace;
}

.label-text.sub {
  opacity: 0.85;
}

.label-text.sti {
  font-style: italic;
  font-size: var(--type-micro);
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
