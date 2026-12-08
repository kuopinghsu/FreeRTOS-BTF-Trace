<template>
  <!-- All labels and values are escaped by the shared report renderer. -->
  <!-- eslint-disable vue/no-v-html -->
  <div
    class="shared-compare-chart"
    v-html="markup"
  />
</template>
<script setup>
import { computed } from 'vue'
import { comparePairedBarsHtml } from '../utils/uxExplore.js'
const props = defineProps({ rows: { type: Array, default: () => [] }, options: { type: Object, required: true } })
const markup = computed(() => comparePairedBarsHtml(props.rows, props.options))
</script>
<style scoped>
.shared-compare-chart { font-size:var(--type-body); line-height:1.45; margin:var(--sp-2h) 0; }
:deep(.compare-visual-head) { display:flex; justify-content:space-between; gap:var(--sp-3); margin-bottom:var(--sp-2); }
:deep(.compare-visual-title) { font-size:var(--type-xl); font-weight:600; }
:deep(.compare-visual-sub) { color:var(--fg-dim); font-size:var(--type-meta); }
:deep(.compare-legend) { display:flex; gap:var(--sp-2h); font-size:var(--type-micro); }
:deep(.legend-swatch) { display:inline-block; width:12px; height:10px; border-radius:var(--app-r-sm); margin-right:var(--sp-1); }
:deep(.legend-swatch.a), :deep(.paired-fill.a) { background:var(--compare-a); }
:deep(.legend-swatch.b), :deep(.paired-fill.b) { background:var(--compare-b); }
:deep(.paired-bars) { display:grid; gap:var(--sp-2); }
:deep(.paired-row) { display:grid; grid-template-columns:140px minmax(0, 1fr); gap:var(--sp-2h); align-items:center; }
:deep(.paired-label) { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
:deep(.paired-pair) { display:grid; gap:var(--sp-1h); }
:deep(.paired-line) { display:grid; grid-template-columns:16px minmax(0, 1fr) 90px; gap:var(--sp-1h); align-items:center; }
:deep(.paired-tag) { font-size:var(--type-micro); }
:deep(.paired-track) { display:block; height:10px; border-radius:var(--app-r-sm); background:color-mix(in srgb, var(--fg) 8%, transparent); overflow:hidden; }
:deep(.paired-fill) { display:block; height:10px; border-radius:var(--app-r-sm); width:var(--w); }
:deep(.paired-value) { text-align:right; font-variant-numeric:tabular-nums; }
</style>
