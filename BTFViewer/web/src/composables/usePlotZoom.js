import { computed, ref, shallowRef } from 'vue'
import {
  HISTOGRAM_ZOOM_CLICK,
  histogramZoomStates,
  panHistogramView,
  zoomHistogramView,
} from '../utils/histogramModel.js'
import { wheelZoomFactor } from '../utils/zoomPresets.js'

/**
 * Zoom of a chart along its horizontal axis: Ctrl+wheel or a pinch at the pointer,
 * a drag or Shift+wheel moves the view, a double-click shows all again.
 *
 * @param {() => object|null} getModel the model that is shown, made with `view`
 * @param {() => any[]} getSource its samples and scale; the zoom ends with them
 */
export function usePlotZoom(getModel, getSource) {
  const state = shallowRef(null) // { view, source }
  /** [lo, hi], or null: all of the scale. */
  const view = computed(() => {
    if (!state.value) return null
    const source = getSource()
    return state.value.source.every((part, i) => part === source[i]) ? state.value.view : null
  })
  const show = next => { state.value = next && { view: next, source: getSource() } }
  const dragging = ref(false)
  let drag = null // { x, clientX, view } where a drag began
  let pinch = 1

  /** An x of the screen as one of the picture; null while it is not shown. */
  function pictureX(svg, clientX) {
    const ctm = svg?.getScreenCTM?.()
    return ctm ? (clientX - ctm.e) / ctm.a : null
  }

  function zoomBy(factor, x = null) {
    const model = getModel()
    if (model) show(zoomHistogramView(model, factor, x))
  }

  function fit() {
    show(null)
    endDrag()
  }

  /** Shows `from` moved by `dx` of the picture. */
  function pan(from, dx) {
    const model = getModel()
    if (!model || !from) return
    const plotW = model.width - model.margin.left - model.margin.right
    show(panHistogramView(model, from, dx / plotW))
  }

  function onWheel(event) {
    const svg = event.currentTarget
    if (event.ctrlKey || event.metaKey) {
      event.preventDefault()
      zoomBy(wheelZoomFactor(event), pictureX(svg, event.clientX))
      return
    }
    const sideways = event.deltaX || (event.shiftKey ? event.deltaY : 0)
    if (!view.value || !sideways || (!event.shiftKey && Math.abs(sideways) < Math.abs(event.deltaY))) return
    event.preventDefault()
    const pixels = event.deltaMode ? sideways * 40 : sideways
    pan(view.value, pictureX(svg, pixels) - pictureX(svg, 0))
  }

  // Safari's pinch on a touch pad; other browsers send a wheel with Ctrl.
  function onGesture(event) {
    event.preventDefault()
    if (event.type === 'gesturechange') {
      zoomBy(event.scale / pinch, pictureX(event.currentTarget, event.clientX))
    }
    pinch = event.scale
  }

  function onPointerDown(event) {
    if (event.button !== 0 || !view.value) return
    drag = { x: pictureX(event.currentTarget, event.clientX), clientX: event.clientX, view: view.value }
  }

  function onPointerMove(event) {
    if (!drag) return
    if (!event.buttons) {
      endDrag()
      return
    }
    // Up to there it can still be a click on what is below the pointer.
    if (!dragging.value) {
      if (Math.abs(event.clientX - drag.clientX) <= 3) return
      dragging.value = true
      event.currentTarget.setPointerCapture?.(event.pointerId)
    }
    pan(drag.view, drag.x - pictureX(event.currentTarget, event.clientX))
  }

  function endDrag() {
    drag = null
    dragging.value = false
  }

  const buttons = computed(() => {
    const { canIn, canOut, canFit } = histogramZoomStates(getModel())
    return [
      { icon: 'zout', name: 'Zoom out', title: 'Zoom out  (Ctrl+wheel)', off: !canOut, run: () => zoomBy(1 / HISTOGRAM_ZOOM_CLICK) },
      { icon: 'zin', name: 'Zoom in', title: 'Zoom in  (Ctrl+wheel). Drag the chart to move along it.', off: !canIn, run: () => zoomBy(HISTOGRAM_ZOOM_CLICK) },
      { icon: 'fit', name: 'Fit', title: 'Show all of it  (double-click the chart)', off: !canFit, run: fit },
    ]
  })

  return {
    view,
    dragging,
    buttons,
    zoomBy,
    fit,
    /** For `v-on` of the svg. */
    listeners: {
      wheel: onWheel,
      gesturestart: onGesture,
      gesturechange: onGesture,
      pointerdown: onPointerDown,
      pointermove: onPointerMove,
      pointerup: endDrag,
      pointercancel: endDrag,
      lostpointercapture: endDrag,
      dblclick: event => { if (!event.target.closest('.plot-point')) fit() },
    },
  }
}
