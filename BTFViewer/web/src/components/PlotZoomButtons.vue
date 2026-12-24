<template>
  <span class="plot-zoom-btns">
    <button
      v-for="btn in zoom.buttons.value"
      :key="btn.icon"
      type="button"
      class="plot-zoom-btn"
      :title="btn.title"
      :aria-label="`${btn.name} the ${name}`"
      :disabled="btn.off"
      @click="btn.run"
    >
      <svg
        viewBox="0 0 16 16"
        fill="currentColor"
        aria-hidden="true"
      >
        <path
          fill-rule="evenodd"
          :d="IC[btn.icon]"
        />
      </svg>
    </button>
  </span>
</template>

<script setup>
import { IC } from '../utils/toolbarIcons.js'

defineProps({
  /** What `usePlotZoom` gave. */
  zoom: { type: Object, required: true },
  /** Of the chart, for screen readers. */
  name: { type: String, required: true },
})
</script>

<style scoped>
.plot-zoom-btns {
  flex: 0 0 auto;
  display: inline-flex;
  gap: var(--sp-0h);
}

/* Without a frame until the pointer is on it: the chart is what one sees. */
.plot-zoom-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-1h);
  background: transparent;
  border: 0;
  border-radius: var(--app-r-md);
  color: var(--fg-dim);
  cursor: pointer;
}

.plot-zoom-btn svg {
  width: calc(var(--type-body) * 0.6 + 8px);
  height: calc(var(--type-body) * 0.6 + 8px);
}

.plot-zoom-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover);
  color: var(--fg);
}

.plot-zoom-btn:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>
