/**
 * Whether a key belongs to an input method (Chinese, Japanese, Korean), such as
 * the Enter that accepts a candidate or the Esc that drops it. Safari sends that
 * key after the composition has ended, with keyCode 229.
 */
export const isImeKey = (e) => !!e.isComposing || e.keyCode === 229

/** Handler for `@keydown.enter` and `@keydown.esc` of a text field: `fn`, but not for a key of an input method. */
export const unlessIme = (fn) => (e) => {
  if (isImeKey(e)) return
  e.preventDefault()
  fn()
}
