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

  watch(el, svg => {
    observer?.disconnect()
    observer = null
    if (!svg || typeof ResizeObserver === 'undefined') return
    observer = new ResizeObserver(() => read(svg))
    observer.observe(svg)
    read(svg)
  }, { flush: 'post' })
  onBeforeUnmount(() => observer?.disconnect())

  return size
}
