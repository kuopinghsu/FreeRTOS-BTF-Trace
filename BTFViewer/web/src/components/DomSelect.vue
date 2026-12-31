<template>
  <div
    ref="rootEl"
    class="dom-select"
    :class="[attrs.class, { open, disabled }]"
    v-bind="passthroughAttrs"
  >
    <button
      ref="triggerEl"
      type="button"
      class="dom-select-trigger"
      :disabled="disabled"
      :title="title"
      :aria-label="ariaLabel || undefined"
      :aria-expanded="open ? 'true' : 'false'"
      aria-haspopup="listbox"
      @click="toggle"
      @keydown="onTriggerKeydown"
    >
      <span class="dom-select-label">{{ displayLabel }}</span>
      <svg
        class="dom-select-chevron"
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 16 16"
        width="12"
        height="12"
        aria-hidden="true"
      >
        <path
          fill="currentColor"
          d="M4.2 6.2 8 10l3.8-3.8L13 7.4 8 12.4 3 7.4z"
        />
      </svg>
    </button>
    <Teleport :to="menuDocument?.body || 'body'">
      <ul
        v-if="open"
        ref="listEl"
        class="dom-select-list"
        role="listbox"
        :aria-label="ariaLabel || title || undefined"
        :style="listStyle"
      >
        <li
          v-for="opt in items"
          :key="String(opt.value)"
          role="option"
          :aria-selected="isSelected(opt) ? 'true' : 'false'"
          :class="{ selected: isSelected(opt), disabled: opt.disabled }"
          :title="opt.title || opt.label"
          @mousedown.prevent="pick(opt)"
        >
          {{ opt.label }}
        </li>
      </ul>
    </Teleport>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, ref, useAttrs, watch } from 'vue'
import {
  domSelectValueEqual,
  normalizeDomSelectOptions,
  placeDomSelectList,
} from '../utils/domSelect.js'

defineOptions({ inheritAttrs: false })

const props = defineProps({
  modelValue: { type: [String, Number, Boolean], default: '' },
  options: { type: Array, default: () => [] },
  disabled: { type: Boolean, default: false },
  title: { type: String, default: '' },
  ariaLabel: { type: String, default: '' },
  placeholder: { type: String, default: '' },
  maxHeight: { type: Number, default: 280 },
  menuWidth: { type: Number, default: 0 },
})

const emit = defineEmits(['update:modelValue', 'change'])
const attrs = useAttrs()
const passthroughAttrs = computed(() => Object.fromEntries(
  Object.entries(attrs).filter(([key]) => key !== 'class'),
))

const rootEl = ref(null)
const triggerEl = ref(null)
const listEl = ref(null)
const open = ref(false)
const listStyle = ref({})
let closer = null
const menuDocument = ref(null)

const items = computed(() => normalizeDomSelectOptions(props.options))

const displayLabel = computed(() => {
  const hit = items.value.find(o => domSelectValueEqual(o.value, props.modelValue))
  if (hit) return hit.label
  if (props.placeholder) return props.placeholder
  return items.value[0]?.label ?? ''
})

function isSelected(opt) {
  return domSelectValueEqual(opt.value, props.modelValue)
}

function placeMenu() {
  const el = triggerEl.value || rootEl.value
  if (!el) return
  const { innerWidth, innerHeight } = el.ownerDocument.defaultView
  listStyle.value = placeDomSelectList(el.getBoundingClientRect(), {
    maxHeight: props.maxHeight,
    zIndex: 12050,
    viewportWidth: innerWidth,
    viewportHeight: innerHeight,
    listWidth: listEl.value?.offsetWidth,
  })
  if (props.menuWidth) {
    const width = Math.min(props.menuWidth, innerWidth - 16)
    Object.assign(listStyle.value, { width: `${width}px`, minWidth: `${width}px`, maxWidth: `${width}px`, left: `${Math.max(8, Math.min(el.getBoundingClientRect().left, innerWidth - width - 8))}px` })
  }
}

// Before all other handlers, so that Escape closes the list and not the dialog
// around it too, also where a click does not focus the button (Safari).
function closeOnEscape(ev) {
  if (ev.key !== 'Escape') return
  ev.preventDefault()
  ev.stopPropagation()
  open.value = false
}

function unbindCloser() {
  if (!closer) return
  menuDocument.value.removeEventListener('mousedown', closer)
  menuDocument.value.removeEventListener('keydown', closeOnEscape, true)
  menuDocument.value.removeEventListener('scroll', placeMenu, true)
  menuDocument.value.defaultView?.removeEventListener('resize', placeMenu)
  menuDocument.value = null
  closer = null
}

function bindCloser() {
  unbindCloser()
  nextTick(() => {
    placeMenu()
    const sel = listEl.value?.querySelector('[aria-selected="true"]')
    sel?.scrollIntoView({ block: 'nearest' })
  })
  closer = (e) => {
    const t = e.target
    if (rootEl.value?.contains(t)) return
    if (listEl.value?.contains(t)) return
    open.value = false
  }
  const doc = rootEl.value.ownerDocument
  menuDocument.value = doc
  doc.addEventListener('mousedown', closer)
  doc.addEventListener('keydown', closeOnEscape, true)
  doc.addEventListener('scroll', placeMenu, true)
  doc.defaultView?.addEventListener('resize', placeMenu)
}

watch(open, (v) => {
  if (v) bindCloser()
  else unbindCloser()
})

onBeforeUnmount(unbindCloser)

function toggle() {
  if (props.disabled) return
  open.value = !open.value
}

function pick(opt) {
  if (!opt || opt.disabled) return
  if (!domSelectValueEqual(opt.value, props.modelValue)) {
    emit('update:modelValue', opt.value)
    emit('change', opt.value)
  }
  open.value = false
}

function onTriggerKeydown(ev) {
  if (props.disabled) return
  if (ev.key === 'ArrowDown' || ev.key === 'F4' || ev.key === ' ') {
    ev.preventDefault()
    open.value = true
  } else if (ev.key === 'Enter' && open.value) {
    ev.preventDefault()
    const sel = items.value.find(o => isSelected(o)) || items.value[0]
    if (sel) pick(sel)
  }
}
</script>

<style scoped>
.dom-select {
  position: relative;
  display: block;
  width: 100%;
  min-width: 0;
}
.dom-select-trigger {
  width: 100%;
  height: 100%;
  box-sizing: border-box;
  margin: 0;
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  padding: 0;
  border: 0;
  border-radius: inherit;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.dom-select.disabled .dom-select-trigger {
  opacity: 0.55;
  cursor: default;
}
.dom-select-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dom-select-chevron {
  flex: 0 0 auto;
  opacity: 0.75;
}
.dom-select.open .dom-select-trigger {
  outline: 1px solid var(--accent, #0e639c);
  outline-offset: -1px;
}
</style>

<style>
/* Teleported list — must match page theme and appear in tab capture. */
.dom-select-list {
  /* Has its final width when it is measured, before placeMenu sets its place. */
  position: fixed;
  width: max-content;
  max-width: calc(100vw - 16px);
  box-sizing: border-box;
  margin: 0;
  padding: var(--sp-1) 0;
  list-style: none;
  overflow: auto;
  background: var(--tb-bg, var(--panel-bg, var(--input-bg, #2a2a2a)));
  color: var(--fg, #ddd);
  border: 1px solid var(--border, #555);
  border-radius: var(--app-r-sm);
  box-shadow: 0 8px 20px rgba(0, 0, 0, 0.35);
  font-size: var(--ui-font-size, 13px);
  z-index: 12050;
}
.dom-select-list li {
  padding: var(--sp-1h) var(--sp-2h);
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.dom-select-list li:hover:not(.disabled),
.dom-select-list li.selected {
  background: color-mix(in srgb, var(--accent, #0e639c) 22%, transparent);
}
.dom-select-list li.disabled {
  opacity: 0.45;
  cursor: default;
}
</style>
