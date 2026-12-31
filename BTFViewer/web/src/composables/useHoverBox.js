import { shallowRef, watch } from 'vue'
import { placeHoverBox } from '../utils/hoverBox.js'

/**
 * The style that puts the hover box `el` next to its anchor, inside the area
 * around it. The size of the box is known only after its text was rendered.
 *
 * @param {import('vue').Ref<HTMLElement|null>} el
 * @param {() => [number, number, ...any]} source x and y of the anchor, then what changes the size
 */
export function useHoverBox(el, source) {
  const style = shallowRef({ left: '0px', top: '0px' })
  watch(source, ([x, y]) => {
    const area = el.value?.offsetParent
    if (!area) return
    const { left, top } = placeHoverBox(
      x, y, el.value.offsetWidth, el.value.offsetHeight, area.clientWidth, area.clientHeight)
    style.value = { left: `${left}px`, top: `${top}px` }
  }, { flush: 'post' })
  return style
}
