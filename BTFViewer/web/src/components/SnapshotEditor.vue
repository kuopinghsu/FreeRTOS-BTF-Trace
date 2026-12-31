<template>
  <div
    class="se-overlay"
    @mousedown.self="onBackdropDown"
    @click.self="onBackdropClick"
    @keydown.stop
  >
    <div
      ref="winEl"
      class="se-win"
      role="dialog"
      aria-modal="true"
      aria-label="Snapshot Editor"
      tabindex="-1"
      :style="winStyle"
      @mousedown="onChromeMouseDown"
      @keydown.tab="trapFocus"
    >
      <!-- ── Undo, redo | clear … zoom | ? ─────────────────────────── -->
      <div
        class="se-toolbar"
        role="toolbar"
        aria-label="Editor commands"
        @mousedown="onWinDragStart"
      >
        <button
          class="se-btn flat icon"
          title="Undo  (Ctrl+Z)"
          aria-label="Undo"
          :disabled="!canUndo"
          @click="undo"
          v-html="snapIcon('undo')"
        />
        <button
          class="se-btn flat icon"
          title="Redo  (Ctrl+Shift+Z)"
          aria-label="Redo"
          :disabled="!canRedo"
          @click="redo"
          v-html="snapIcon('redo')"
        />
        <span class="se-sep" />
        <button
          class="se-btn flat"
          title="Remove all annotations and the crop. Undo brings them back."
          :disabled="!shapes.length && !crop"
          @click="clearAll"
        >
          <span v-html="snapIcon('trash')" />Clear All
        </button>
        <span class="se-stretch" />
        <button
          class="se-btn flat icon"
          title="Zoom out  (Ctrl+-)"
          aria-label="Zoom out"
          :disabled="isFit"
          @click="zoomBy(1 / 1.25)"
          v-html="snapIcon('zoomout')"
        />
        <button
          class="se-btn flat se-zoom-val"
          title="Show it at 100%"
          @click="zoomActual"
        >
          {{ Math.round(scale * 100) }}%
        </button>
        <button
          class="se-btn flat icon"
          title="Zoom in  (Ctrl++)"
          aria-label="Zoom in"
          :disabled="zoom >= maxZoom - 1e-4"
          @click="zoomBy(1.25)"
          v-html="snapIcon('zoomin')"
        />
        <button
          class="se-btn flat"
          title="Show all of the picture  (Ctrl+0)"
          :disabled="isFit"
          @click="zoomFit"
        >
          Fit
        </button>
        <span class="se-sep" />
        <button
          class="se-btn flat icon"
          title="Keyboard and mouse shortcuts  (?)"
          aria-label="Keyboard and mouse shortcuts"
          @click="shortcutsOpen = true"
          v-html="snapIcon('help')"
        />
      </div>

      <!-- ── Tools ──────────────────────────────────────────────────── -->
      <div
        class="se-rail"
        role="toolbar"
        aria-label="Tools"
        aria-orientation="vertical"
      >
        <template
          v-for="(t, i) in TOOLS"
          :key="t.id"
        >
          <span
            v-if="TOOL_GROUPS.includes(i)"
            class="se-rail-sep"
          />
          <button
            class="se-rail-btn"
            :class="{ on: tool === t.id }"
            :title="`${t.name}  (${t.key})\n${hintOf(t)}`"
            :aria-label="t.name"
            :aria-pressed="tool === t.id"
            @click="setTool(t.id)"
            v-html="snapIcon(t.id, 17)"
          />
        </template>
      </div>

      <!-- ── Picture ────────────────────────────────────────────────── -->
      <div class="se-view">
        <div
          ref="bodyEl"
          class="se-body"
          @scroll.passive="onScroll"
          @wheel="onWheel"
          @touchstart="onTouch"
          @touchmove="onTouch"
          @touchend="onTouch"
          @gesturestart="onGesture"
          @gesturechange="onGesture"
        >
          <div
            ref="picEl"
            class="se-pic"
            :style="picStyle"
            @mousedown="onMouseDown"
            @mousemove="onHover"
            @mouseleave="onLeave"
            @dblclick="onDoubleClick"
            @contextmenu.prevent="onContextMenu"
          >
            <img
              :src="imageUrl"
              alt=""
              draggable="false"
            >
            <canvas ref="canvasEl" />
            <textarea
              v-if="textEdit.active"
              ref="textareaEl"
              v-model="textEdit.value"
              class="se-text-input"
              :style="textInputStyle"
              rows="1"
              spellcheck="false"
              aria-label="Text"
              @mousedown.stop
              @dblclick.stop
              @contextmenu.stop
              @keydown.enter.exact="onTextEnter"
              @blur="commitText"
            />
          </div>
        </div>

        <div
          v-if="picking"
          class="se-pill se-pick-tip"
        >
          Click a color in the picture, or press Esc
        </div>
        <div
          v-if="picking && loupe"
          class="se-pill se-loupe"
          :style="{ left: `${loupe.x}px`, top: `${loupe.y}px`, transform: loupe.turn }"
        >
          <span :style="{ background: loupe.color }" />{{ loupe.color }}
        </div>
        <Transition name="se-fade">
          <div
            v-if="status.text"
            class="se-pill se-status"
            :class="{ error: status.error }"
            role="status"
          >
            {{ status.text }}
          </div>
        </Transition>
      </div>

      <!-- ── Settings: of the selected shape, else of the tool ──────── -->
      <div
        ref="panelEl"
        class="se-panel"
      >
        <div class="se-settings">
          <div class="se-row head">
            <span class="se-title">{{ panelTitle }}</span>
            <span class="se-dim">{{ panelSize }}</span>
          </div>
          <p class="se-hint">
            {{ panelHint }}
          </p>

          <div
            v-if="kind !== 'blur' && kind !== 'crop'"
            class="se-colors"
          >
            <div class="se-row head">
              <span>Color</span>
              <input
                class="se-code"
                type="text"
                spellcheck="false"
                aria-label="Code of the color"
                :value="shownColor"
                @change="applyCode"
                @keydown.enter.prevent="$event.target.blur()"
              >
            </div>
            <div class="se-swatches">
              <button
                v-for="[code, name] in swatches"
                :key="code"
                class="se-swatch"
                :class="{ on: code === shownColor, light: isLight(code) }"
                :style="{ '--se-swatch': code }"
                :title="`${name}  ${code}`"
                :aria-label="name"
                :aria-pressed="code === shownColor"
                @click="setColor(code)"
              />
            </div>
            <div class="se-pair">
              <label
                class="se-btn"
                title="Mix a color, or type its code"
              >
                Custom…
                <input
                  type="color"
                  aria-label="Custom color"
                  :value="shownColor"
                  @input="setColor($event.target.value, false)"
                  @change="setColor($event.target.value)"
                >
              </label>
              <button
                class="se-btn"
                :class="{ on: picking }"
                :aria-pressed="picking"
                title="Take a color from the picture"
                @click="setPicking(!picking)"
              >
                <span v-html="snapIcon('pipette')" />Pick
              </button>
            </div>
          </div>

          <template
            v-for="s in sliders"
            :key="s.name"
          >
            <label
              v-if="s.show"
              class="se-row"
            >
              <span class="se-lbl">{{ s.name }}</span>
              <input
                class="se-range"
                type="range"
                :min="s.min"
                :max="s.max"
                :value="s.value"
                :style="{ '--se-at': `${(s.value - s.min) / (s.max - s.min) * 100}%` }"
                @input="s.set(+$event.target.value)"
              >
              <span class="se-val">{{ s.value }}{{ s.unit }}</span>
            </label>
            <div
              v-if="s.name === 'Thickness' && on(DASHABLE_KINDS)"
              class="se-row"
            >
              <span class="se-lbl">Line</span>
              <div
                class="se-seg"
                role="group"
                aria-label="Line"
              >
                <button
                  v-for="[name, val] in [['Solid', false], ['Dashed', true]]"
                  :key="name"
                  :class="{ on: shownDashed === val }"
                  :aria-pressed="shownDashed === val"
                  @click="setDashed(val)"
                >
                  {{ name }}
                </button>
              </div>
            </div>
            <label
              v-if="s.name === 'Opacity' && hasWords"
              class="se-row"
            >
              <span class="se-lbl">{{ kind === 'text' ? 'Text' : 'Label' }}</span>
              <input
                class="se-field"
                type="text"
                :value="(kind === 'text' ? shape.text : shape.label) || ''"
                :placeholder="kind === 'text' ? '' : 'None'"
                @input="setWords($event.target.value)"
                @keydown.enter="onWordsEnter"
              >
            </label>
          </template>

          <div
            v-if="crop"
            class="se-crop"
            :class="{ alone: kind === 'crop' }"
          >
            <div
              v-if="kind !== 'crop'"
              class="se-row head"
            >
              <b>Crop</b>
              <span class="se-dim">{{ pixelSizeText(crop.w, crop.h) }}</span>
            </div>
            <button
              class="se-btn"
              title="Show and save all of the picture again"
              @click="clearCrop"
            >
              Remove Crop
            </button>
          </div>
        </div>

        <!-- What can be done with the shape stays in sight. -->
        <div
          v-if="shape"
          class="se-actions"
        >
          <div
            v-if="shapes.length > 1"
            class="se-pair"
          >
            <button
              v-for="[to, tip] in ORDER"
              :key="to"
              class="se-btn icon"
              :title="tip"
              :aria-label="tip.split('  ')[0]"
              :disabled="to.startsWith('back') ? selectedIdx === 0 : selectedIdx === shapes.length - 1"
              @click="reorder(to)"
              v-html="snapIcon(to)"
            />
          </div>
          <div class="se-pair">
            <button
              class="se-btn"
              title="Duplicate  (Ctrl+D)"
              @click="duplicateSelected"
            >
              <span v-html="snapIcon('duplicate')" />Duplicate
            </button>
            <button
              class="se-btn"
              title="Delete  (Del)"
              @click="deleteSelected"
            >
              <span v-html="snapIcon('trash')" />Delete
            </button>
          </div>
        </div>
      </div>

      <!-- ── What comes out, and where to ───────────────────────────── -->
      <div class="se-footer">
        <span class="se-dim">{{ outputText }}</span>
        <span class="se-stretch" />
        <button
          class="se-btn"
          @click="handleClose"
        >
          Close
        </button>
        <button
          class="se-btn"
          title="Save the picture with its annotations  (Ctrl+S)"
          @click="saveAsPng"
        >
          <span v-html="snapIcon('save')" />Save PNG…
        </button>
        <button
          class="se-btn primary"
          title="Copy the picture with its annotations  (Ctrl+C)"
          @click="copyToClipboard"
        >
          <span v-html="snapIcon('copy')" />Copy to Clipboard
        </button>
      </div>

      <!-- ── Menu of a shape ────────────────────────────────────────── -->
      <div
        v-if="menu"
        class="se-menu-back"
        @mousedown.stop.prevent="menu = null"
        @contextmenu.prevent="menu = null"
      >
        <div
          ref="menuEl"
          class="se-menu"
          role="menu"
          :style="{ left: `${menu.x}px`, top: `${menu.y}px` }"
          @mousedown.stop.prevent
          @keydown="onMenuKey"
        >
          <template
            v-for="(item, i) in menuItems"
            :key="i"
          >
            <hr v-if="!item">
            <button
              v-else
              role="menuitem"
              :disabled="item.off"
              @click="menu = null; item.run()"
            >
              {{ item.name }}
            </button>
          </template>
        </div>
      </div>

      <!-- ── "?" ────────────────────────────────────────────────────── -->
      <Transition name="se-fade">
        <div
          v-if="shortcutsOpen"
          class="se-over"
          @click.self="shortcutsOpen = false"
        >
          <div
            class="se-card"
            role="dialog"
            aria-label="Snapshot Editor Shortcuts"
          >
            <div class="se-row head">
              <span class="se-title">Snapshot Editor Shortcuts</span>
              <button
                class="se-btn"
                @click="shortcutsOpen = false"
              >
                Close
              </button>
            </div>
            <div class="se-keys">
              <div
                v-for="half in [SHORTCUTS.slice(0, 2), SHORTCUTS.slice(2)]"
                :key="half[0][0]"
              >
                <section
                  v-for="[group, rows] in half"
                  :key="group"
                >
                  <h4>{{ group }}</h4>
                  <template
                    v-for="[keys, what] in rows"
                    :key="keys"
                  >
                    <span>
                      <template
                        v-for="(k, i) in keys.split(' / ')"
                        :key="k"
                      ><i v-if="i">/</i><kbd>{{ k }}</kbd></template>
                    </span>
                    <span>{{ what }}</span>
                  </template>
                </section>
              </div>
            </div>
          </div>
        </div>
      </Transition>

      <!-- ── Unsaved annotations ────────────────────────────────────── -->
      <div
        v-if="discardOpen"
        class="se-over"
      >
        <div
          class="se-card ask"
          role="alertdialog"
          aria-labelledby="se-ask"
          aria-describedby="se-ask-more"
        >
          <span
            id="se-ask"
            class="se-title"
          >Discard the annotations?</span>
          <p id="se-ask-more">
            They are neither saved nor copied, and are lost when this window closes.
          </p>
          <div class="se-row end">
            <button
              class="se-btn"
              @click="emit('close')"
            >
              Discard
            </button>
            <button
              ref="keepEl"
              class="se-btn primary"
              @click="discardOpen = false"
            >
              Keep Editing
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, shallowRef, reactive, computed, watch, onMounted, onBeforeUnmount, nextTick } from 'vue'
import { snapIcon } from '../utils/snapshotEditorIcons.js'
import { TOOLS, TOOL_GROUPS, SHAPE_HINTS, SHORTCUTS, COLORS } from '../utils/snapshotEditorText.js'
import {
  STROKE_KINDS, DASHABLE_KINDS, BADGE_RADIUS,
  buildShape, cloneShape, cursorForHandle, dragHandle, dragSide,
  handleAnchor, hitControlPoint, hitTest, isDashed, isTrivial, labelAngle, labelCenter,
  moveShape, nextBadgeNumber, ownHit, paintCrop, paintSelection, paintShapes,
  pixelSizeText, shapeSizeText, sideAnchor, textWidth,
} from '../utils/snapshotShapes.js'
import { wheelZoomFactor } from '../utils/zoomPresets.js'
import { isImeKey, unlessIme } from '../utils/imeKeys.js'

const props = defineProps({
  imageUrl: { type: String, required: true },
  downloadFilename: { type: String, default: 'annotated-snapshot.png' },
})
const emit = defineEmits(['close'])

const ORDER = [
  ['back', 'Send to the back'], ['backward', 'Send backward  ([)'],
  ['forward', 'Bring forward  (])'], ['front', 'Bring to the front'],
]
const TOOL_KEYS = Object.fromEntries(TOOLS.map(t => [t.key.toLowerCase(), t.id]))

const winEl      = ref(null)
const bodyEl     = ref(null)
const picEl      = ref(null)
const canvasEl   = ref(null)
const textareaEl = ref(null)
const panelEl    = ref(null)
const menuEl     = ref(null)
const keepEl     = ref(null)

const tool = ref('select')
// What the next shapes get.
const color     = ref('#ff4444')
const lineWidth = ref(3)
const fontSize  = ref(20)
const badgeSize = ref(2 * BADGE_RADIUS)
const dashed    = ref(false)
const recentColors = ref([])

const shapes      = ref([])
const crop        = ref(null)          // { x, y, w, h }
const drawing     = ref(null)          // the shape that is being drawn
const selectedIdx = ref(-1)
const textEdit    = reactive({ active: false, value: '', shapeIdx: -1, x: 0, y: 0 })

const image       = shallowRef(null)
const picking     = ref(false)         // the next click takes a colour
const loupe       = ref(null)
const menu        = ref(null)
const shortcutsOpen = ref(false)
const discardOpen   = ref(false)
const status        = reactive({ text: '', error: false })

const imgW = computed(() => image.value?.naturalWidth || 1)
const imgH = computed(() => image.value?.naturalHeight || 1)

// ── Undo / redo ───────────────────────────────────────────────────────────────
// Every entry is a copy of the shapes and of the crop.

const HISTORY_LIMIT = 100
let history = []
const histIndex = ref(-1)
const histLast  = ref(-1)
let _histTimer  = null

const canUndo = computed(() => histIndex.value > 0 || textEdit.active)
const canRedo = computed(() => histIndex.value < histLast.value)

function pushHistory() {
  // This is also the entry for what a timer still waits with.
  clearTimeout(_histTimer)
  _histTimer = null
  history = history.slice(Math.max(0, histIndex.value + 2 - HISTORY_LIMIT), histIndex.value + 1)
  history.push({ shapes: shapes.value.map(cloneShape), crop: crop.value && { ...crop.value } })
  histIndex.value = histLast.value = history.length - 1
}

// One entry for many small changes, such as those of a slider.
function scheduleHistory() {
  clearTimeout(_histTimer)
  _histTimer = setTimeout(pushHistory, 350)
}

function flushHistory() {
  if (_histTimer) pushHistory()
}

function restoreHistory(idx) {
  histIndex.value = idx
  shapes.value = history[idx].shapes.map(cloneShape)
  crop.value = history[idx].crop && { ...history[idx].crop }
  endGesture()
  if (selectedIdx.value >= shapes.value.length) selectedIdx.value = -1
}

function undo() {
  if (textEdit.active) { cancelText(); return }
  flushHistory()
  if (histIndex.value > 0) restoreHistory(histIndex.value - 1)
}

function redo() {
  if (textEdit.active) return
  flushHistory()
  if (canRedo.value) restoreHistory(histIndex.value + 1)
}

function clearAll() {
  cancelText()
  if (!shapes.value.length && !crop.value) return
  shapes.value = []
  crop.value = null
  selectedIdx.value = -1
  endGesture()
  pushHistory()
}

// ── Settings ──────────────────────────────────────────────────────────────────

/** The shape that the settings are about. A text that is new belongs to none yet. */
const shape = computed(() =>
  drawing.value || (textEdit.active && textEdit.shapeIdx < 0)
    ? null
    : shapes.value[selectedIdx.value] || null)
/** Whose settings are shown; "Select" has those of all kinds. */
const kind = computed(() => shape.value?.type ?? (tool.value === 'select' ? null : tool.value))
const on = kinds => kind.value === null || kinds.has(kind.value)

const hintOf = t => (t.id === 'crop' && crop.value
  ? 'Drag again to keep another part.'
  : t.hint.replace('{n}', nextBadgeNumber(shapes.value)))
const toolInfo = computed(() => TOOLS.find(t => t.id === tool.value))
const panelTitle = computed(() => {
  if (!shape.value) return toolInfo.value.name
  return TOOLS.find(t => t.id === (kind.value === 'dash' ? 'line' : kind.value)).name
})
const panelHint = computed(() => (shape.value ? SHAPE_HINTS[kind.value] : hintOf(toolInfo.value)))
const panelSize = computed(() => {
  const s = drawing.value || shape.value
  if (s) return shapeSizeText(s)
  return tool.value === 'crop' && crop.value ? pixelSizeText(crop.value.w, crop.value.h) : ''
})
const outputText = computed(() => (crop.value
  ? `Cropped to ${pixelSizeText(crop.value.w, crop.value.h)}`
  : pixelSizeText(imgW.value, imgH.value)))

const shownColor  = computed(() => shape.value?.color || color.value)
const shownDashed = computed(() => (shape.value ? isDashed(shape.value) : dashed.value))
const swatches = computed(() => [
  ...COLORS,
  ...recentColors.value.filter(c => !COLORS.some(([code]) => code === c)).slice(0, 4).map(c => [c, 'Used before']),
])
const hasWords = computed(() => !!shape.value && (kind.value === 'text' || DASHABLE_KINDS.has(kind.value)))

const sliders = computed(() => {
  const s = shape.value
  return [
    {
      name: 'Thickness', min: 1, max: 20, show: on(STROKE_KINDS), set: setWidth,
      value: s ? s.width : lineWidth.value,
    },
    {
      name: 'Size', min: 16, max: 100, show: kind.value === 'badge', set: setBadgeSize,
      value: s ? Math.round(2 * (s.r || BADGE_RADIUS)) : badgeSize.value,
    },
    {
      name: 'Strength', min: 1, max: 10, show: !!s && kind.value === 'blur', set: v => setShapeProp('strength', v),
      value: s?.strength || 4,
    },
    {
      name: 'Opacity', min: 10, max: 100, unit: '%', show: !!s && kind.value !== 'blur',
      set: v => setShapeProp('opacity', v / 100),
      value: Math.round((s?.opacity ?? 1) * 100),
    },
    {
      name: 'Text size', min: 10, max: 72, set: setFontSize,
      show: kind.value === null || kind.value === 'text' || (hasWords.value && !!s.label),
      value: (kind.value === 'text' ? s?.fontSize : s?.labelFontSize) ?? fontSize.value,
    },
  ]
})

function setShapeProp(key, val) {
  if (!shape.value) return
  shape.value[key] = val
  scheduleHistory()
}

function setWidth(val) {
  lineWidth.value = val
  if (STROKE_KINDS.has(shape.value?.type)) setShapeProp('width', val)
}

function setDashed(val) {
  dashed.value = val
  setShapeProp('dashed', val)
}

function setBadgeSize(val) {
  badgeSize.value = val
  if (shape.value?.type === 'badge') setShapeProp('r', val / 2)
}

function setFontSize(val) {
  fontSize.value = val
  setShapeProp(shape.value?.type === 'text' ? 'fontSize' : 'labelFontSize', val)
}

function setWords(text) {
  if (!shape.value) return
  if (kind.value === 'text') {
    shape.value.text = text
  } else {
    setLabel(shape.value, text)
  }
  scheduleHistory()
}

function setLabel(s, text) {
  if (text) {
    s.label = text
    s.labelFontSize ??= fontSize.value
  } else {
    delete s.label
    delete s.labelFontSize
  }
}

/** The colour of the selected shape, if there is one, and of the next ones. */
function setColor(code, done = true) {
  color.value = code
  setShapeProp('color', code)
  if (done) recentColors.value = [code, ...recentColors.value.filter(c => c !== code)].slice(0, 6)
}

/** "#rrggbb", "rrggbb" or "#rgb" typed as the code of the colour. */
function applyCode(e) {
  let code = e.target.value.trim().replace(/^#/, '').toLowerCase()
  if (/^[0-9a-f]{3}$/.test(code)) code = [...code].map(c => c + c).join('')
  if (/^[0-9a-f]{6}$/.test(code)) setColor(`#${code}`)
  e.target.value = shownColor.value
}

function isLight(code) {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(code.slice(i, i + 2), 16))
  return 0.299 * r + 0.587 * g + 0.114 * b > 150
}

// A field that is gone, or is now about something else, has not the keyboard.
watch(kind, () => nextTick(() => {
  const at = document.activeElement
  if (!at || at === document.body || (panelEl.value?.contains(at) && isTextField(at))) focusWin()
}))

// ── Colour from the picture ───────────────────────────────────────────────────

let _pixel = null

function pixelColor(x, y) {
  if (!image.value || x < 0 || y < 0 || x >= imgW.value || y >= imgH.value) return null
  if (!_pixel) {
    const c = document.createElement('canvas')
    c.width = c.height = 1
    _pixel = c.getContext('2d', { willReadFrequently: true })
  }
  _pixel.clearRect(0, 0, 1, 1)
  _pixel.drawImage(image.value, Math.floor(x), Math.floor(y), 1, 1, 0, 0, 1, 1)
  const [r, g, b] = _pixel.getImageData(0, 0, 1, 1).data
  return `#${[r, g, b].map(v => v.toString(16).padStart(2, '0')).join('')}`
}

function setPicking(val) {
  picking.value = val
  loupe.value = null
}

function moveLoupe(e, pos) {
  const code = pixelColor(pos.x, pos.y)
  if (!code) { loupe.value = null; return }
  const r = bodyEl.value.getBoundingClientRect()
  const [x, y] = [e.clientX - r.left, e.clientY - r.top]
  const [left, up] = [x > r.width - 120, y > r.height - 60]
  loupe.value = {
    color: code,
    x: x + (left ? -16 : 16),
    y: y + (up ? -16 : 16),
    turn: `translate(${left ? '-100%' : '0'}, ${up ? '-100%' : '0'})`,
  }
}

// ── What is done with a shape ─────────────────────────────────────────────────

function duplicateSelected() {
  commitText()
  if (!shapes.value[selectedIdx.value]) return
  const copy = cloneShape(shapes.value[selectedIdx.value])
  moveShape(copy, 12, 12)
  shapes.value.push(copy)
  selectedIdx.value = shapes.value.length - 1
  pushHistory()
}

function reorder(to) {
  // The text being typed belongs to a shape by its number, which changes here.
  commitText()
  const i = selectedIdx.value
  const last = shapes.value.length - 1
  if (i < 0 || last < 1) return
  const at = { back: 0, front: last, backward: Math.max(0, i - 1), forward: Math.min(last, i + 1) }[to]
  shapes.value.splice(at, 0, ...shapes.value.splice(i, 1))
  selectedIdx.value = at
  pushHistory()
}

function deleteSelected() {
  if (!shapes.value[selectedIdx.value]) return
  cancelText()
  shapes.value.splice(selectedIdx.value, 1)
  selectedIdx.value = -1
  endGesture()
  pushHistory()
}

function clearCrop() {
  if (!crop.value) return
  crop.value = null
  pushHistory()
}

const menuItems = computed(() => {
  const s = shapes.value[selectedIdx.value]
  if (!s) return []
  const alone = shapes.value.length < 2
  const words = s.type === 'text' ? 'Edit Text' : s.label ? 'Edit Label' : 'Add Label'
  return [
    ...(s.type === 'text' || DASHABLE_KINDS.has(s.type)
      ? [{ name: words, run: () => beginEditShapeText(selectedIdx.value) }] : []),
    { name: 'Duplicate', run: duplicateSelected },
    null,
    { name: 'Bring to Front', run: () => reorder('front'), off: alone },
    { name: 'Send to Back', run: () => reorder('back'), off: alone },
    null,
    { name: 'Delete', run: deleteSelected },
  ]
})

function onContextMenu(e) {
  commitText()
  const pos = getPos(e)
  const hit = hitTest(shapes.value, pos.x, pos.y, scale.value)
  if (hit < 0 || _gesture) return
  selectedIdx.value = hit
  const r = winEl.value.getBoundingClientRect()
  menu.value = { x: e.clientX - r.left, y: e.clientY - r.top }
  nextTick(() => {
    const m = menuEl.value
    if (!m) return
    menu.value = {
      x: Math.max(4, Math.min(menu.value.x, r.width - m.offsetWidth - 4)),
      y: Math.max(4, Math.min(menu.value.y, r.height - m.offsetHeight - 4)),
    }
    m.querySelector('button:not(:disabled)')?.focus()
  })
}

function onMenuKey(e) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
  e.preventDefault()
  const items = [...menuEl.value.querySelectorAll('button:not(:disabled)')]
  const step = e.key === 'ArrowDown' ? 1 : items.length - 1
  items[(items.indexOf(document.activeElement) + step) % items.length].focus()
}
watch(menu, (now) => { if (!now) focusWin() })

// ── Zoom ──────────────────────────────────────────────────────────────────────
// scale = fitScale (all of the picture is seen, at most 100%) × zoom (1 = "Fit").

const MAT = 24          // space around the picture
const SCALE_MAX = 8
const fitScale = ref(1)
const zoom     = ref(1)
const maxZoom  = computed(() => Math.max(1, SCALE_MAX / fitScale.value))
const scale    = computed(() => Math.min(SCALE_MAX, Math.max(0.02, fitScale.value * zoom.value)))
const isFit    = computed(() => Math.abs(zoom.value - 1) < 1e-4)

/** Zoom; what is at (x, y) of the window, else in the middle of the view, stays there. */
function zoomTo(z, x, y) {
  const [body, pic] = [bodyEl.value, picEl.value]
  if (!body || !pic) return
  if (x === undefined) {
    const b = body.getBoundingClientRect()
    x = b.left + b.width / 2
    y = b.top + b.height / 2
  }
  const r = pic.getBoundingClientRect()
  const [fx, fy] = [(x - r.left) / r.width, (y - r.top) / r.height]
  zoom.value = Math.min(maxZoom.value, Math.max(1, z))
  nextTick(() => {
    const now = pic.getBoundingClientRect()
    body.scrollLeft += now.left + fx * now.width - x
    body.scrollTop  += now.top + fy * now.height - y
  })
}
const zoomBy     = f => zoomTo(zoom.value * f)
const zoomFit    = () => zoomTo(1)
const zoomActual = () => zoomTo(1 / fitScale.value)

/** "Fit" follows the size of the window. */
function fitToView() {
  const body = bodyEl.value
  if (!body || !image.value) return
  const fit = Math.max(0.02, Math.min(
    1, (body.offsetWidth - 2 * MAT) / imgW.value, (body.offsetHeight - 2 * MAT) / imgH.value))
  if (Math.abs(fit - fitScale.value) > 1e-6) {
    const was = scale.value
    const fitted = isFit.value
    fitScale.value = fit
    zoom.value = fitted ? 1 : Math.min(maxZoom.value, Math.max(1, was / fit))
  }
  scheduleRedraw()
}

// Ctrl/Cmd + wheel. Browsers also send a pinch on a touch pad this way, as
// many small steps.
function onWheel(e) {
  if (!(e.ctrlKey || e.metaKey)) return
  e.preventDefault()
  zoomTo(zoom.value * wheelZoomFactor(e), e.clientX, e.clientY)
}

// Two fingers on a touch screen, and Safari's pinch on a touch pad.
let _touching = false
let _pinch    = 1
function onTouch(e) {
  _touching = e.touches.length === 2
  if (!_touching) return
  e.preventDefault()
  const [a, b] = e.touches
  const spread = Math.max(1, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY))
  if (e.type === 'touchmove') {
    zoomTo(zoom.value * spread / _pinch, (a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2)
  }
  _pinch = spread
}
function onGesture(e) {
  e.preventDefault()
  if (_touching) return // on a touch screen both arrive
  if (e.type === 'gesturechange') zoomTo(zoom.value * e.scale / _pinch, e.clientX, e.clientY)
  _pinch = e.scale
}

// ── The window ────────────────────────────────────────────────────────────────

const winSize   = ref(null)
const winOffset = reactive({ x: 0, y: 0 })
const winStyle  = computed(() => ({
  ...(winSize.value ? { width: `${winSize.value.w}px`, height: `${winSize.value.h}px` } : {}),
  transform: winOffset.x || winOffset.y ? `translate(${winOffset.x}px, ${winOffset.y}px)` : 'none',
}))

/** Room for the picture and what is around it, wider than high by the golden ratio. */
function openingSize() {
  const [body, win] = [bodyEl.value, winEl.value]
  const PHI = 1.618
  const maxW = Math.min(window.innerWidth * 0.97, 1600)
  const maxH = Math.min(window.innerHeight * 0.95, 1000)
  const aroundW = win.offsetWidth - body.offsetWidth + 2 * MAT
  const aroundH = win.offsetHeight - body.offsetHeight + 2 * MAT
  const fit = Math.min(1, (maxW - aroundW) / imgW.value, (maxH - aroundH) / imgH.value)
  const w0 = imgW.value * fit + aroundW
  const h0 = imgH.value * fit + aroundH
  let w = Math.max(w0, h0 * PHI)
  let h = Math.max(h0, w0 / PHI)
  if (w > maxW) { w = maxW; h = Math.max(h0, maxW / PHI) }
  if (h > maxH) { h = maxH; w = Math.min(maxW, Math.max(w0, maxH * PHI)) }
  // Room for the settings of a shape also around a small picture.
  return {
    w: Math.round(Math.max(w, Math.min(860, maxW))),
    h: Math.round(Math.max(h, Math.min(600, maxH))),
  }
}

function track(move, end) {
  const stop = (e) => {
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', stop)
    _stopTracking = null
    if (e) end?.(e)
  }
  _stopTracking?.()
  _stopTracking = stop
  window.addEventListener('mousemove', move)
  window.addEventListener('mouseup', stop)
}
let _stopTracking = null

function onWinDragStart(e) {
  if (e.button !== 0 || e.target.closest('button')) return
  e.preventDefault()
  const from = { x: winOffset.x - e.clientX, y: winOffset.y - e.clientY }
  const maxX = Math.max(0, window.innerWidth / 2 - 80)
  const maxY = Math.max(0, window.innerHeight / 2 - 60)
  track((m) => {
    winOffset.x = Math.round(Math.max(-maxX, Math.min(maxX, from.x + m.clientX)))
    winOffset.y = Math.round(Math.max(-maxY, Math.min(maxY, from.y + m.clientY)))
  })
}

const focusWin = () => winEl.value?.focus({ preventScroll: true })

/** A click on a button leaves the keyboard to the picture. */
function onChromeMouseDown(e) {
  _backdropDown = false
  if (e.target.closest('button')) e.preventDefault()
}

// A drag that began in the window may end on the backdrop: that is no click on it.
let _backdropDown = false
function onBackdropDown() {
  _backdropDown = true
}
function onBackdropClick() {
  if (_backdropDown) handleClose()
}

function trapFocus(e) {
  const root = [...winEl.value.querySelectorAll('.se-card')].pop() || winEl.value
  const all = [...root.querySelectorAll('button:not(:disabled), input:not(:disabled), textarea')]
    .filter(el => el.offsetParent !== null)
  if (!all.length) return
  const [first, last, at] = [all[0], all[all.length - 1], document.activeElement]
  if (!root.contains(at) || (e.shiftKey ? at === first || at === winEl.value : at === last)) {
    e.preventDefault()
    ;(e.shiftKey ? last : first).focus()
  }
}

// ── Closing ───────────────────────────────────────────────────────────────────

const stateText = () => JSON.stringify([shapes.value, crop.value])
let _kept = ''          // what was last saved or copied

function handleClose() {
  commitText()
  if ((shapes.value.length || crop.value) && stateText() !== _kept) {
    discardOpen.value = true
    nextTick(() => keepEl.value?.focus())
  } else {
    emit('close')
  }
}
watch([discardOpen, shortcutsOpen], (now) => { if (!now.some(Boolean)) focusWin() })

// ── Mouse ─────────────────────────────────────────────────────────────────────

let _gesture = null     // { kind: 'move' | 'handle' | 'draw' | 'pan', … }
const cursor = ref('default')
const panning = ref(false)
const spaceDown = ref(false)

const picStyle = computed(() => ({
  width:  `${Math.round(imgW.value * scale.value)}px`,
  height: `${Math.round(imgH.value * scale.value)}px`,
  cursor: panning.value ? 'grabbing' : spaceDown.value ? 'grab' : picking.value ? 'crosshair' : cursor.value,
}))

function getPos(e) {
  const r = picEl.value.getBoundingClientRect()
  return {
    x: (e.clientX - r.left) * imgW.value / r.width,
    y: (e.clientY - r.top) * imgH.value / r.height,
  }
}

/** Nothing follows the pointer any more, also while the button is down. */
function endGesture() {
  _gesture = null
  panning.value = false
  drawing.value = null
}

function grab(idx, pos, changed = false) {
  selectedIdx.value = idx
  cursor.value = 'move'
  _gesture = { kind: 'move', shape: shapes.value[idx], prev: pos, changed }
}

/** Whether there is more of the picture than the view shows. */
function canPan() {
  const body = bodyEl.value
  return !!body && (body.scrollWidth > body.clientWidth || body.scrollHeight > body.clientHeight)
}

/** The picture follows the pointer; `click`: it may still become a click. */
function beginPan(e, click) {
  const body = bodyEl.value
  panning.value = !click
  _gesture = { kind: 'pan', click, at: { x: e.clientX, y: e.clientY }, left: body.scrollLeft, top: body.scrollTop }
}

function onMouseDown(e) {
  if (e.button !== 0) return
  e.preventDefault()
  const pos = getPos(e)
  if (spaceDown.value) {
    beginPan(e, false)
    track(onDrag, onDrop)
    return
  }
  if (picking.value) {
    const code = pixelColor(pos.x, pos.y)
    setPicking(false)
    if (code) setColor(code)
    return
  }
  // This may remove a text, which gives the others new numbers: first of all.
  commitText()
  focusWin()
  press(e, pos)
  if (_gesture) track(onDrag, onDrop)
}

function press(e, pos) {
  const near = scale.value
  // A number or a text is moved with the tool that makes such, too.
  const own = ownHit(shapes.value, tool.value, pos.x, pos.y, near)
  if (own >= 0) { grab(own, pos); return }

  if (tool.value === 'text') {
    selectedIdx.value = -1
    openText(-1, pos.x, pos.y, '')
    return
  }
  if (tool.value === 'badge') {
    shapes.value.push({
      type: 'badge', color: color.value,
      x: pos.x, y: pos.y, n: nextBadgeNumber(shapes.value), r: badgeSize.value / 2,
    })
    selectedIdx.value = shapes.value.length - 1
    pushHistory()
    return
  }
  if (tool.value !== 'crop') {
    const s = shapes.value[selectedIdx.value]
    const handle = hitControlPoint(s, pos.x, pos.y, near)
    if (handle) {
      const side = handle.length === 1
      _gesture = {
        kind: 'handle', shape: s, handle, side, changed: false,
        anchor: side ? sideAnchor(s, handle) : handleAnchor(s, handle),
      }
      return
    }
    const hit = hitTest(shapes.value, pos.x, pos.y, near)
    if (hit >= 0) {
      if (!(e.ctrlKey || e.metaKey)) { grab(hit, pos); return }
      shapes.value.push(cloneShape(shapes.value[hit]))
      grab(shapes.value.length - 1, pos, true)
      return
    }
  }
  if (tool.value === 'select' && canPan()) { beginPan(e, true); return }
  selectedIdx.value = -1
  if (tool.value === 'select') return
  _gesture = { kind: 'draw', from: pos }
}

const drawn = (from, pos, e) => buildShape(
  tool.value, from, pos, { color: color.value, width: lineWidth.value, dashed: dashed.value }, e.shiftKey)

function onDrag(e) {
  const g = _gesture
  if (!g) return
  if (g.kind === 'pan') {
    const [dx, dy] = [e.clientX - g.at.x, e.clientY - g.at.y]
    if (g.click && Math.hypot(dx, dy) < 3) return
    g.click = false
    panning.value = true
    bodyEl.value.scrollTo(g.left - dx, g.top - dy)
    return
  }
  const pos = getPos(e)
  if (g.kind === 'draw') {
    drawing.value = drawn(g.from, pos, e)
    return
  }
  if (g.kind === 'move') {
    // A click with an unsteady hand does not move it.
    if (!g.changed && Math.hypot(pos.x - g.prev.x, pos.y - g.prev.y) * scale.value < 3) return
    moveShape(g.shape, pos.x - g.prev.x, pos.y - g.prev.y)
    g.prev = pos
  } else if (g.side) {
    dragSide(g.shape, g.handle, pos, g.anchor)
  } else {
    dragHandle(g.shape, g.handle, pos, g.anchor, e.shiftKey)
  }
  g.changed = true
}

function onDrop(e) {
  const g = _gesture
  if (!g) return
  endGesture()
  if (g.kind === 'pan') {
    if (g.click) selectedIdx.value = -1
    return
  }
  if (g.kind !== 'draw') {
    if (g.changed) pushHistory()
    return
  }
  const s = drawn(g.from, getPos(e), e)
  if (isTrivial(s)) return
  if (s.type === 'crop') {
    const [x, y] = [Math.max(0, s.x), Math.max(0, s.y)]
    const [w, h] = [Math.min(imgW.value, s.x + s.w) - x, Math.min(imgH.value, s.y + s.h) - y]
    if (w < 1 || h < 1) return
    crop.value = { x, y, w, h }
  } else {
    shapes.value.push(s)
    selectedIdx.value = shapes.value.length - 1
  }
  pushHistory()
}

function onHover(e) {
  if (_gesture) return
  const pos = getPos(e)
  if (picking.value) { moveLoupe(e, pos); return }
  const near = scale.value
  if (tool.value === 'badge' || tool.value === 'text' || tool.value === 'crop') {
    // A press with these tools takes no handle and no other shape.
    cursor.value = ownHit(shapes.value, tool.value, pos.x, pos.y, near) >= 0
      ? 'move' : tool.value === 'text' ? 'text' : 'crosshair'
    return
  }
  const handle = hitControlPoint(shapes.value[selectedIdx.value], pos.x, pos.y, near)
  cursor.value = handle ? cursorForHandle(handle)
    : hitTest(shapes.value, pos.x, pos.y, near) >= 0 ? 'move'
    : tool.value !== 'select' ? 'crosshair' : canPan() ? 'grab' : 'default'
}

function onLeave() {
  loupe.value = null
}

function onDoubleClick(e) {
  if (picking.value) return
  commitText()
  const pos = getPos(e)
  const hit = hitTest(shapes.value, pos.x, pos.y, scale.value)
  if (hit < 0) return
  const { type } = shapes.value[hit]
  if (type === 'text' || DASHABLE_KINDS.has(type)) beginEditShapeText(hit)
  else selectedIdx.value = hit
}

function setTool(id) {
  commitText()
  setPicking(false)
  tool.value = id
  cursor.value = id === 'select' ? 'default' : id === 'text' ? 'text' : 'crosshair'
}

// ── Texts and labels ──────────────────────────────────────────────────────────

const textInputStyle = computed(() => {
  const k = scale.value
  const s = shapes.value[textEdit.shapeIdx]
  const isLabel = !!s && s.type !== 'text'
  const size = (isLabel ? s.labelFontSize : s?.fontSize) ?? fontSize.value
  const ink = s?.color || color.value
  const at = isLabel ? labelCenter(s) : s || textEdit
  // The letters stay where they are when the field closes.
  const [dx, dy] = [5, 1 + 0.1 * size * k]
  return {
    left: `${at.x * k - (isLabel ? 0 : dx)}px`,
    top: `${at.y * k - (isLabel ? 0 : dy)}px`,
    width: `${Math.max(80, (textWidth(textEdit.value, size) + size) * k + 2 * dx)}px`,
    fontSize: `${size * k}px`,
    color: ink,
    background: isLight(ink) ? 'rgba(0, 0, 0, 0.47)' : 'rgba(255, 255, 255, 0.75)',
    ...(isLabel ? { transform: `translate(-50%, -50%) rotate(${labelAngle(s)}rad)`, textAlign: 'center' } : {}),
  }
})

function openText(shapeIdx, x, y, value) {
  Object.assign(textEdit, { active: true, shapeIdx, x, y, value })
  nextTick(() => { textareaEl.value?.focus(); textareaEl.value?.select() })
}

function beginEditShapeText(idx) {
  const s = shapes.value[idx]
  if (!s) return
  commitText()
  endGesture()
  selectedIdx.value = idx
  openText(idx, 0, 0, (s.type === 'text' ? s.text : s.label) || '')
}

function cancelText() {
  if (!textEdit.active) return
  Object.assign(textEdit, { active: false, shapeIdx: -1, value: '' })
  focusWin()
}

function commitText() {
  if (!textEdit.active) return
  const { shapeIdx, x, y } = textEdit
  const text = textEdit.value.trim()
  const s = shapes.value[shapeIdx]
  const typing = document.activeElement === textareaEl.value
  // First: this comes again when the field loses the keyboard.
  Object.assign(textEdit, { active: false, shapeIdx: -1, value: '' })
  if (typing) focusWin()
  const before = s && (s.type === 'text' ? s.text : s.label || '')
  if (!s) {
    if (!text) return
    shapes.value.push({ type: 'text', color: color.value, fontSize: fontSize.value, x, y, text })
    selectedIdx.value = shapes.value.length - 1
  } else if (before === text) {
    return
  } else if (s.type !== 'text') {
    setLabel(s, text)
  } else if (text) {
    s.text = text
  } else {
    shapes.value.splice(shapeIdx, 1)
    selectedIdx.value = -1
  }
  pushHistory()
}

const onTextEnter = unlessIme(commitText)
const onWordsEnter = unlessIme(focusWin)

// ── Keyboard ──────────────────────────────────────────────────────────────────

const isTextField = el => !!el && (el.tagName === 'TEXTAREA' || el.isContentEditable
  || (el.tagName === 'INPUT' && el.type === 'text'))

/** Esc takes back one thing at a time, and closes the window when there is none. */
function onEscape() {
  if (discardOpen.value) discardOpen.value = false
  else if (menu.value) menu.value = null
  else if (shortcutsOpen.value) shortcutsOpen.value = false
  else if (textEdit.active) cancelText()
  else if (picking.value) setPicking(false)
  else if (isTextField(document.activeElement)) focusWin()
  else if (selectedIdx.value >= 0) selectedIdx.value = -1
  else if (tool.value !== 'select') setTool('select')
  // Not the crop: that has its own button.
  else handleClose()
}

const COMMANDS = {
  z: undo, y: redo, d: duplicateSelected, c: copyToClipboard, s: saveAsPng,
  0: zoomFit, '+': () => zoomBy(1.25), '=': () => zoomBy(1.25), '-': () => zoomBy(1 / 1.25),
}

function onDocKeyDown(e) {
  // The window behind gets no key. What comes from in here goes to its field or
  // button first; the overlay stops it after that.
  if (!winEl.value?.contains(e.target)) e.stopPropagation()
  if (isImeKey(e)) return
  if (e.key === 'Escape') { e.preventDefault(); onEscape(); return }
  if (discardOpen.value || menu.value) return
  if (isTextField(document.activeElement)) return
  if (e.key === '?') {
    e.preventDefault()
    e.stopImmediatePropagation()
    shortcutsOpen.value = !shortcutsOpen.value
    return
  }
  if (shortcutsOpen.value) return
  if (e.ctrlKey || e.metaKey) {
    const key = e.key.toLowerCase()
    const run = key === 'z' && e.shiftKey ? redo : COMMANDS[key]
    if (!run || e.altKey) return
    e.preventDefault()
    // The key that opened this window may still be down.
    if (!(e.repeat && (key === 'c' || key === 's'))) run()
    return
  }
  if (!e.altKey && onPlainKey(e)) e.preventDefault()
}

function onPlainKey(e) {
  const at = document.activeElement
  if (e.key === ' ') {
    if (at?.tagName === 'BUTTON' || at?.tagName === 'INPUT') return false
    spaceDown.value = true
    return true
  }
  if (e.key === 'Delete' || e.key === 'Backspace') {
    if (selectedIdx.value >= 0) deleteSelected()
    else clearCrop()
    return true
  }
  if (e.key.startsWith('Arrow')) {
    const s = shapes.value[selectedIdx.value]
    if (!s || at?.type === 'range') return false
    const step = e.shiftKey ? 10 : 1
    moveShape(s,
      e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0,
      e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0)
    scheduleHistory()
    return true
  }
  if (e.key === '[' || e.key === ']') {
    reorder(e.key === '[' ? 'backward' : 'forward')
    return true
  }
  if (/^[0-9]$/.test(e.key)) {
    setWidth(Number(e.key) || 10)
    return true
  }
  const id = !e.shiftKey && TOOL_KEYS[e.key.toLowerCase()]
  if (id) setTool(id)
  return !!id
}

function onDocKeyUp(e) {
  if (e.key === ' ') spaceDown.value = false
  // Nor does a help handler of the window behind get the "?".
  if (e.key === '?' && !isTextField(document.activeElement)) e.stopImmediatePropagation()
}

function onDocKeyPress(e) {
  if (e.key !== '?' || isTextField(document.activeElement)) return
  e.preventDefault()
  e.stopImmediatePropagation()
}

// ── Drawing ───────────────────────────────────────────────────────────────────
// The browser shows the picture; the canvas over it has only the annotations,
// with the pixels of the screen. It covers what is seen and some space around
// that, so that it also moves with the picture while the view is scrolled.

const SPARE = 240
let _covered = null     // the part of the picture under the canvas, in screen pixels
let _rafId   = null

function scheduleRedraw() {
  _rafId ??= requestAnimationFrame(() => { _rafId = null; redraw() })
}

function seenPart(spare) {
  const [body, pic] = [bodyEl.value, picEl.value]
  const x = Math.max(0, Math.floor(body.scrollLeft - pic.offsetLeft - spare))
  const y = Math.max(0, Math.floor(body.scrollTop - pic.offsetTop - spare))
  return {
    x,
    y,
    right: Math.min(pic.offsetWidth, Math.ceil(body.scrollLeft - pic.offsetLeft + body.clientWidth + spare)),
    bottom: Math.min(pic.offsetHeight, Math.ceil(body.scrollTop - pic.offsetTop + body.clientHeight + spare)),
  }
}

function onScroll() {
  const seen = seenPart(0)
  const c = _covered
  if (!c || seen.x < c.x || seen.y < c.y || seen.right > c.right || seen.bottom > c.bottom) scheduleRedraw()
}

function redraw() {
  const canvas = canvasEl.value
  if (!canvas || !image.value) return
  const c = _covered = seenPart(SPARE)
  const [w, h] = [Math.max(1, c.right - c.x), Math.max(1, c.bottom - c.y)]
  const dpr = window.devicePixelRatio || 1
  const [pw, ph] = [Math.round(w * dpr), Math.round(h * dpr)]
  if (canvas.width !== pw || canvas.height !== ph) { canvas.width = pw; canvas.height = ph }
  Object.assign(canvas.style, { left: `${c.x}px`, top: `${c.y}px`, width: `${w}px`, height: `${h}px` })

  const ctx = canvas.getContext('2d')
  const k = scale.value
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, pw, ph)
  ctx.setTransform(k * dpr, 0, 0, k * dpr, -c.x * dpr, -c.y * dpr)

  const now = drawing.value
  paintAll(ctx, now && now.type !== 'crop' ? [...shapes.value, now] : shapes.value)
  if (crop.value) paintCrop(ctx, crop.value, imgW.value, imgH.value, k)
  if (now?.type === 'crop') paintCrop(ctx, now, 0, 0, k)
  if (shape.value && !textEdit.active) paintSelection(ctx, shape.value, k)
}

function paintAll(ctx, list) {
  const s = textEdit.active && shapes.value[textEdit.shapeIdx]
  paintShapes(ctx, list, {
    image: image.value,
    fontSize: fontSize.value,
    editing: s ? { shape: s, text: textEdit.value } : null,
  })
}

watch([shapes, crop, drawing, selectedIdx, textEdit, scale, image], scheduleRedraw, { deep: true })

// ── Copy and save ─────────────────────────────────────────────────────────────

let _statusTimer = null

function showStatus(text, error = false) {
  Object.assign(status, { text, error })
  clearTimeout(_statusTimer)
  _statusTimer = setTimeout(() => { status.text = '' }, error ? 4000 : 2500)
}

/** The picture with its annotations, or the part of it that is kept. */
function finalPicture() {
  const c = crop.value || { x: 0, y: 0, w: imgW.value, h: imgH.value }
  const out = document.createElement('canvas')
  out.width = Math.max(1, Math.round(c.w))
  out.height = Math.max(1, Math.round(c.h))
  const ctx = out.getContext('2d')
  ctx.translate(-Math.round(c.x), -Math.round(c.y))
  ctx.drawImage(image.value, 0, 0)
  paintAll(ctx, shapes.value)
  return new Promise(done => out.toBlob(done, 'image/png'))
}

async function copyToClipboard() {
  commitText()
  if (!image.value) return
  const state = stateText()
  const picture = finalPicture()
  if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write && window.isSecureContext) {
    try {
      // Safari only allows this at once: it waits for the picture itself.
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': picture })])
      _kept = state
      showStatus('Copied to clipboard!')
      return
    } catch { /* saved below */ }
  }
  save(await picture, state, 'Clipboard unavailable — saved as PNG.')
}

async function saveAsPng() {
  commitText()
  if (!image.value) return
  const state = stateText()
  save(await finalPicture(), state, `Saved as ${props.downloadFilename}`)
}

function save(blob, state, text) {
  if (!blob) { showStatus('Failed to capture image.', true); return }
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = props.downloadFilename
  a.click()
  URL.revokeObjectURL(url)
  _kept = state
  showStatus(text)
}

// ── Lifecycle ─────────────────────────────────────────────────────────────────

let _resized = null

onMounted(() => {
  const img = new Image()
  img.onload = () => {
    image.value = img
    winSize.value = openingSize()
    nextTick(fitToView)
  }
  img.onerror = () => showStatus('The picture cannot be shown.', true)
  img.src = props.imageUrl

  _resized = new ResizeObserver(fitToView)
  _resized.observe(bodyEl.value)
  document.addEventListener('keydown', onDocKeyDown, true)
  document.addEventListener('keyup', onDocKeyUp, true)
  document.addEventListener('keypress', onDocKeyPress, true)
  pushHistory()         // nothing: what the first undo goes back to
  nextTick(focusWin)
})

onBeforeUnmount(() => {
  _resized?.disconnect()
  document.removeEventListener('keydown', onDocKeyDown, true)
  document.removeEventListener('keyup', onDocKeyUp, true)
  document.removeEventListener('keypress', onDocKeyPress, true)
  _stopTracking?.()
  cancelAnimationFrame(_rafId)
  clearTimeout(_histTimer)
  clearTimeout(_statusTimer)
})
</script>

<style scoped>
.se-overlay {
  position: fixed;
  inset: 0;
  z-index: 10000;
  display: flex;
  align-items: center;
  justify-content: center;
  background: color-mix(in srgb, #000 58%, transparent);

  --se-surface: var(--panel-bg, #252526);
  --se-inset:   var(--bg, #1e1e1e);
  --se-line:    var(--border, #3c3c3c);
  --se-fg:      var(--fg, #d4d4d4);
  --se-accent:  var(--accent, #4f8bff);
  /* Edges of what can be clicked, and texts that say something in passing. */
  --se-edge:    color-mix(in srgb, var(--se-fg) 28%, var(--se-surface));
  --se-dim:     color-mix(in srgb, var(--se-fg) 72%, var(--se-surface));
  --se-hover:   color-mix(in srgb, var(--se-fg) 9%, transparent);
  /* White letters are on this. */
  --se-solid:   color-mix(in srgb, var(--se-accent) 78%, #000);
  --se-mat:     color-mix(in srgb, var(--se-inset) 88%, #000);
  --se-base:    var(--type-body);
  --se-height:  calc(var(--se-base) + 18px);
  --se-side:    calc(var(--se-base) + 22px);
}

.se-win {
  position: relative;
  display: grid;
  grid-template: "toolbar toolbar toolbar" auto "rail view panel" minmax(0, 1fr) "footer footer footer" auto / auto minmax(0, 1fr) auto;
  width: min(97vw, 1000px);
  height: min(95vh, 640px);
  max-width: 97vw;
  max-height: 95vh;
  overflow: hidden;
  background: var(--se-surface);
  color: var(--se-fg);
  font-family: var(--font-ui);
  font-size: var(--se-base);
  line-height: 1.35;
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-xl);
  box-shadow: 0 28px 70px -12px rgba(0, 0, 0, 0.55);
  user-select: none;
  outline: none;
}

/* ── Buttons ───────────────────────────────────────────────────────────────── */
.se-btn {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-2);
  height: var(--se-height);
  padding: 0 var(--sp-3);
  box-sizing: border-box;
  background: transparent;
  color: inherit;
  font: inherit;
  white-space: nowrap;
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-md);
  cursor: pointer;
}
.se-btn > span { display: contents; }
.se-btn :deep(svg),
.se-rail-btn :deep(svg) { display: block; flex: none; }
.se-btn:hover:not(:disabled) { background: var(--se-hover); }
.se-btn:disabled { opacity: 0.45; cursor: default; }
.se-btn.flat { border-color: transparent; }
.se-btn.icon { padding: 0; }
.se-btn.flat.icon { width: var(--se-side); height: var(--se-side); }
.se-btn.on,
.se-btn.primary {
  background: var(--se-solid);
  border-color: var(--se-solid);
  color: #fff;
}
.se-btn.primary { font-weight: 600; }
.se-btn.on:hover:not(:disabled),
.se-btn.primary:hover:not(:disabled) { background: color-mix(in srgb, var(--se-solid) 88%, #fff); }

.se-btn:focus-visible,
.se-btn:focus-within,
.se-rail-btn:focus-visible,
.se-swatch:focus-visible,
.se-seg button:focus-visible,
.se-range:focus-visible,
.se-field:focus,
.se-code:focus {
  outline: 2px solid var(--se-accent);
  outline-offset: 1px;
}

.se-sep {
  width: 1px;
  height: 18px;
  margin: 0 var(--sp-1h);
  background: var(--se-line);
}
.se-stretch { flex: 1; }
.se-dim { color: var(--se-dim); font-size: var(--type-meta); }
.se-title { font-size: var(--type-lg); font-weight: 700; }

/* ── Toolbar: its free space moves the window ──────────────────────────────── */
.se-toolbar {
  grid-area: toolbar;
  display: flex;
  align-items: center;
  gap: var(--sp-0h);
  padding: var(--sp-2) var(--sp-2h) var(--sp-2) var(--sp-2);
  border-bottom: 1px solid var(--se-line);
  cursor: move;
}
.se-zoom-val {
  min-width: calc(var(--se-base) * 3 + 24px);
  padding: 0 var(--sp-1);
  font-variant-numeric: tabular-nums;
}

/* ── Tools ─────────────────────────────────────────────────────────────────── */
.se-rail {
  grid-area: rail;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
  overflow: hidden auto;
  scrollbar-width: none;
  border-right: 1px solid var(--se-line);
}
.se-rail-btn {
  flex: 0 1 calc(var(--se-side) + 2px);
  width: calc(var(--se-side) + 2px);
  min-height: 24px;
  display: grid;
  place-items: center;
  padding: 0;
  background: transparent;
  color: inherit;
  border: none;
  border-radius: var(--app-r-md);
  cursor: pointer;
}
.se-rail-btn:hover { background: var(--se-hover); }
.se-rail-btn.on { background: var(--se-solid); color: #fff; }
.se-rail-sep {
  flex: none;
  height: 1px;
  margin: var(--sp-0h) 0;
  background: var(--se-line);
}

/* ── Picture ───────────────────────────────────────────────────────────────── */
.se-view {
  grid-area: view;
  position: relative;
  min-width: 0;
  min-height: 0;
}
.se-body {
  position: absolute;
  inset: 0;
  display: flex;
  /* `safe`: what is larger than the view can be scrolled to its top and left. */
  align-items: safe center;
  justify-content: safe center;
  overflow: auto;
  padding: var(--sp-5);
  box-sizing: border-box;
  background: var(--se-mat);
}
.se-pic {
  position: relative;
  flex: none;
  /* Where the picture is transparent. */
  background: var(--se-inset);
}
.se-pic img {
  display: block;
  width: 100%;
  height: 100%;
  -webkit-user-drag: none;
}
.se-pic canvas { position: absolute; pointer-events: none; }
.se-text-input {
  position: absolute;
  box-sizing: border-box;
  margin: 0;
  padding: 0 var(--sp-1);
  max-width: none;
  overflow: hidden;
  resize: none;
  outline: none;
  border: 1px dashed var(--se-accent);
  border-radius: var(--app-r-sm);
  font-family: sans-serif;
  font-weight: bold;
  line-height: 1.2;
  white-space: nowrap;
}

.se-pill {
  position: absolute;
  z-index: 1;
  padding: var(--sp-2) var(--sp-4);
  background: var(--se-surface);
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-lg);
  box-shadow: 0 6px 20px -6px rgba(0, 0, 0, 0.45);
  white-space: nowrap;
  pointer-events: none;
}
.se-pick-tip { top: var(--sp-3); left: 50%; transform: translateX(-50%); }
.se-status { bottom: var(--sp-4); left: 50%; transform: translateX(-50%); }
.se-status.error { border-color: var(--semantic-error, #e74c3c); }
.se-loupe {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1h) var(--sp-2h) var(--sp-1h) var(--sp-2);
  font-family: var(--font-mono);
}
.se-loupe span {
  width: 16px;
  height: 16px;
  border: 1px solid var(--se-dim);
  border-radius: var(--app-r-sm);
  box-sizing: border-box;
}

/* ── Settings ──────────────────────────────────────────────────────────────── */
.se-panel {
  grid-area: panel;
  --se-inner: calc(var(--se-base) * 12 + 96px);
  display: flex;
  flex-direction: column;
  width: calc(var(--se-inner) + 32px);
  min-height: 0;
  border-left: 1px solid var(--se-line);
}
.se-settings {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-3) var(--sp-4);
  overflow: hidden auto;
  scrollbar-width: thin;
  scrollbar-gutter: stable both-edges;
}
.se-settings { padding-inline: 0; align-items: center; }
.se-settings > * { width: var(--se-inner); flex: none; }

.se-row {
  display: flex;
  align-items: center;
  min-height: calc(var(--se-base) + 22px);
}
.se-row.head { min-height: 0; justify-content: space-between; gap: var(--sp-2); }
.se-row.end { justify-content: flex-end; gap: var(--sp-2); }
/* Two lines in any case: what follows stays where it is. */
.se-hint {
  min-height: 2.7em;
  margin: 0;
  color: var(--se-dim);
  font-size: var(--type-meta);
}
.se-lbl { flex: none; width: calc(var(--se-base) * 5.6); }
.se-val {
  flex: none;
  width: calc(var(--se-base) * 3 + 6px);
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.se-pair { display: flex; gap: var(--sp-2); }
.se-pair > .se-btn { flex: 1 1 0; min-width: 0; }

.se-colors {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-1) 0 var(--sp-2);
}
.se-code {
  box-sizing: content-box;
  width: 7.2ch;
  padding: var(--sp-0h) var(--sp-1);
  margin-right: calc(-1 * var(--sp-1));
  background: transparent;
  color: var(--se-dim);
  font-family: var(--font-mono);
  font-size: var(--type-meta);
  text-align: right;
  border: none;
  border-radius: var(--app-r-sm);
}
.se-code:hover { background: var(--se-hover); }
.se-code:focus { background: var(--se-inset); color: var(--se-fg); }
.se-swatches {
  display: grid;
  grid-template-columns: repeat(8, 1fr);
  grid-auto-rows: calc((var(--se-inner) - 42px) / 8);
  /* Room for colours used before. */
  min-height: calc((var(--se-inner) - 42px) / 8 * 3 + 12px);
  gap: var(--sp-1h);
}
.se-swatch {
  display: grid;
  place-items: center;
  padding: 0;
  background: var(--se-swatch);
  border: 1px solid color-mix(in srgb, var(--se-fg) 28%, transparent);
  border-radius: var(--app-r-sm);
  cursor: pointer;
}
.se-swatch:hover { border-color: color-mix(in srgb, var(--se-fg) 60%, transparent); }
.se-swatch.on {
  border: 2px solid var(--se-surface);
  outline: 2px solid var(--se-accent);
  outline-offset: -1px;
}
.se-swatch.on::after {
  content: '';
  width: 34%;
  height: 60%;
  margin-top: -14%;
  box-sizing: border-box;
  border: solid #fff;
  border-width: 0 2px 2px 0;
  transform: rotate(42deg);
}
.se-swatch.on.light::after { border-color: #1e1e1e; }
.se-btn input[type='color'] {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  opacity: 0;
  cursor: pointer;
}

.se-range {
  flex: 1;
  min-width: 0;
  height: 16px;
  margin: 0;
  background: none;
  appearance: none;
  -webkit-appearance: none;
  border-radius: var(--app-r-md);
  cursor: pointer;
}
.se-range::-webkit-slider-runnable-track {
  height: 4px;
  border-radius: var(--app-r-pill);
  background: linear-gradient(to right, var(--se-accent) var(--se-at), var(--se-edge) var(--se-at));
}
.se-range::-moz-range-track {
  height: 4px;
  border-radius: var(--app-r-pill);
  background: linear-gradient(to right, var(--se-accent) var(--se-at), var(--se-edge) var(--se-at));
}
.se-range::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 16px;
  height: 16px;
  margin-top: -6px;
  box-sizing: border-box;
  background: #fff;
  border: 2px solid var(--se-accent);
  border-radius: 50%;
}
.se-range::-moz-range-thumb {
  width: 16px;
  height: 16px;
  box-sizing: border-box;
  background: #fff;
  border: 2px solid var(--se-accent);
  border-radius: 50%;
}

.se-seg {
  flex: 1;
  display: flex;
  gap: var(--sp-0h);
  height: var(--se-height);
  padding: var(--sp-0h);
  box-sizing: border-box;
  background: var(--se-inset);
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-md);
}
.se-seg button {
  flex: 1;
  padding: 0 var(--sp-1);
  background: transparent;
  color: inherit;
  font: inherit;
  border: none;
  border-radius: var(--app-r-sm);
  cursor: pointer;
}
.se-seg button:hover { background: var(--se-hover); }
.se-seg button.on { background: var(--se-solid); color: #fff; }

.se-field {
  flex: 1;
  min-width: 0;
  height: var(--se-height);
  padding: 0 var(--sp-2);
  box-sizing: border-box;
  background: var(--se-inset);
  color: inherit;
  font: inherit;
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-md);
}
.se-field::placeholder { color: var(--se-dim); }

.se-crop {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
  padding-top: var(--sp-3);
  border-top: 1px solid var(--se-line);
}
.se-crop.alone { margin-top: 0; padding-top: 0; border-top: none; }

.se-actions {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
  border-top: 1px solid var(--se-line);
}

/* ── Footer ────────────────────────────────────────────────────────────────── */
.se-footer {
  grid-area: footer;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
  border-top: 1px solid var(--se-line);
}

/* ── Menu ──────────────────────────────────────────────────────────────────── */
.se-menu-back { position: absolute; inset: 0; z-index: 5; }
.se-menu {
  position: absolute;
  min-width: 160px;
  padding: var(--sp-1);
  background: var(--se-surface);
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-lg);
  box-shadow: 0 12px 32px -8px rgba(0, 0, 0, 0.5);
}
.se-menu button {
  display: block;
  width: 100%;
  padding: var(--sp-1h) var(--sp-3);
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  border: none;
  border-radius: var(--app-r-md);
  outline: none;
  cursor: pointer;
}
.se-menu button:disabled { opacity: 0.45; cursor: default; }
.se-menu button:hover:not(:disabled),
.se-menu button:focus { background: var(--se-solid); color: #fff; }
.se-menu:hover button:focus:not(:hover) { background: transparent; color: inherit; }
.se-menu hr { height: 1px; margin: var(--sp-1) var(--sp-2); border: none; background: var(--se-line); }

/* ── Windows over the editor ───────────────────────────────────────────────── */
.se-over {
  position: absolute;
  inset: 0;
  z-index: 6;
  display: grid;
  place-items: center;
  padding: var(--sp-4);
  background: rgba(0, 0, 0, 0.45);
}
.se-card {
  max-width: 100%;
  max-height: 100%;
  overflow: auto;
  box-sizing: border-box;
  padding: var(--sp-4h) var(--sp-5) var(--sp-5);
  background: var(--se-surface);
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-xl);
  box-shadow: 0 20px 50px -12px rgba(0, 0, 0, 0.6);
}
.se-card.ask { width: 380px; }
.se-card.ask p { margin: var(--sp-2) 0 var(--sp-4); }
.se-keys { display: flex; flex-wrap: wrap; gap: var(--sp-4) 40px; margin-top: var(--sp-3); }
.se-keys > div {
  display: grid;
  grid-template-columns: auto auto;
  align-content: start;
  align-items: center;
  gap: var(--sp-1h) var(--sp-4h);
}
.se-keys section { display: contents; }
.se-keys h4 {
  grid-column: 1 / -1;
  margin: 0;
  padding-bottom: var(--sp-1);
  font-size: inherit;
  border-bottom: 1px solid var(--se-line);
}
.se-keys section + section h4 { margin-top: var(--sp-3); }
.se-keys i { margin: 0 var(--sp-1); font-style: normal; }
.se-keys kbd {
  display: inline-block;
  padding: 1px var(--sp-1h);
  font-family: inherit;
  font-size: var(--type-meta);
  background: var(--se-inset);
  border: 1px solid var(--se-edge);
  border-radius: var(--app-r-sm);
}

.se-fade-enter-active,
.se-fade-leave-active { transition: opacity 0.16s ease; }
.se-fade-enter-from,
.se-fade-leave-to { opacity: 0; }

/* ── Narrow screens: the settings are below the picture ────────────────────── */
@media (max-width: 720px) {
  .se-win {
    grid-template: "toolbar toolbar" auto "rail view" minmax(0, 1fr) "panel panel" minmax(0, 40%) "footer footer" auto / auto minmax(0, 1fr);
  }
  .se-panel { width: auto; border-left: none; border-top: 1px solid var(--se-line); }
  .se-footer .se-dim { display: none; }
}

@media (prefers-reduced-motion: reduce) {
  .se-fade-enter-active,
  .se-fade-leave-active { transition: none; }
}
</style>
