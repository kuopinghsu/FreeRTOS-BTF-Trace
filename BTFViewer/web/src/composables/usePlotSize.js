import { onBeforeUnmount, shallowRef, watch } from 'vue'

/**
 * The size of the svg in `el`, in pixels, and `charW`, how wide a character of
 * its axis names is at most. A chart drawn at this size fills its place, and
 * its text has the size of the text around it.
 *
 * @param {import('vue').Ref<SVGSVGElement|null>} el
 * @param {{ width: number, height: number }} initial until it is known
 */
export function usePlotSize(el, initial) {
  const size = shallowRef({ ...initial, charW: 8 })
  let observer = null
  let textObserver = null

  function read(svg) {
    const { width, height } = svg.getBoundingClientRect()
    if (width < 1 || height < 1) return // it is not shown
    const next = {
      width: Math.max(200, Math.round(width)),
      height: Math.max(120, Math.round(height)),
      charW: Math.max(8, parseFloat(getComputedStyle(svg).fontSize) * 0.66 || 0),
    }
    if (Object.keys(next).some(key => next[key] !== size.value[key])) size.value = next
  }

  function stop() {
    observer?.disconnect()
    textObserver?.disconnect()
    observer = textObserver = null
  }

  watch(el, svg => {
    stop()
    if (!svg || typeof ResizeObserver === 'undefined') return
    observer = new ResizeObserver(() => read(svg))
    observer.observe(svg)
    // Another text size is set at the root; the chart itself may keep its size.
    textObserver = new MutationObserver(() => read(svg))
    // A detached panel is in a window, and so a document, of its own.
    for (const root of new Set([document.documentElement, svg.ownerDocument.documentElement])) {
      textObserver.observe(root, { attributes: true, attributeFilter: ['style', 'class'] })
    }
    read(svg)
  }, { flush: 'post' })
  onBeforeUnmount(stop)

  return size
}
