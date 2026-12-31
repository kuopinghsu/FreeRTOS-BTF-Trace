<template>
  <div
    v-if="lines && lines.length"
    ref="boxEl"
    class="seg-tooltip"
    :style="boxStyle"
  >
    <div
      v-for="(row, i) in lines"
      :key="i"
      class="seg-row"
    >
      <span class="seg-key">{{ row.key }}</span>
      <span
        class="seg-val"
        :class="{ bold: row.bold }"
      >{{ row.val }}</span>
    </div>
  </div>
</template>

<script setup>
import { ref } from 'vue'
import { useHoverBox } from '../composables/useHoverBox.js'

const props = defineProps({
  lines: { type: Array, default: () => [] },
  x:     { type: Number, default: 0 },
  y:     { type: Number, default: 0 },
})

const boxEl = ref(null)
const boxStyle = useHoverBox(boxEl, () => [props.x, props.y, props.lines])
</script>

<style scoped>
.seg-tooltip {
  position: absolute;
  z-index: 100;
  pointer-events: none;
  background: var(--panel-bg);
  border: 1px solid var(--accent);
  border-radius: var(--app-r-sm);
  padding: var(--sp-1h) var(--sp-2h);
  font-family: monospace;
  font-size: var(--type-meta);
  max-width: 420px;
  white-space: nowrap;
  box-shadow: 0 4px 16px rgba(0,0,0,0.4);
}

.seg-row {
  display: flex;
  gap: var(--sp-2);
  line-height: 1.6;
}

.seg-key {
  color: var(--fg-dim);
  min-width: 72px;
  flex-shrink: 0;
}

.seg-val {
  color: var(--fg);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
}

.seg-val.bold {
  font-weight: 700;
}
</style>
