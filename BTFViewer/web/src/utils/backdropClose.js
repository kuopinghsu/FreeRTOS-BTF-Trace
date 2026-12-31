/**
 * `v-backdrop-close="close"` on the backdrop of a dialog: calls `close` for a
 * click on the backdrop itself.
 *
 * A mouse that goes down in the dialog, to select text, and up on the backdrop
 * gives a click on the backdrop as well. That one is no wish to close.
 */
const states = new WeakMap()

export const vBackdropClose = {
  beforeMount(el, { value }) {
    const state = { close: value, down: false }
    states.set(el, state)
    el.addEventListener('mousedown', (e) => { state.down = e.target === el }, true)
    el.addEventListener('click', (e) => {
      const began = state.down
      state.down = false
      if (began && e.target === el) state.close()
    })
  },
  beforeUpdate(el, { value }) {
    states.get(el).close = value
  },
}
