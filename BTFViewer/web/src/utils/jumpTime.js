/**
 * Jump-to-Time input parsing — 1:1 port of desktop
 * `btf_viewer_pkg/stats._parse_time_input` and `_parse_jump_time`.
 *
 * Accepts "1234", "1.5 us", "200ns", "2.5 ms", "0.001 s", "1e3", "5u", "3m",
 * "2 µs" (case-insensitive, optional space).
 * Returns an integer (Python round(): half to even) or null.
 */
import { roundHalfEven } from './numericFormat.js'
import { NS_PER_UNIT } from './timeFormat.js'

const TIME_INPUT_RE = /^([+-]?\d+(?:\.\d*)?(?:e[+-]?\d+)?)\s*(ns?|us?|ms?|s)?$/i
const MULTIPLIERS = { n: 1, u: 1_000, m: 1_000_000, s: 1_000_000_000 }

export const JUMP_TIME_LABEL = 'Enter a time value (e.g. 1.5 µs, 200 ns, 0.001 ms):'
export const JUMP_TIME_PLACEHOLDER = 'e.g. 1.5 us  or  1500 ns'
export const JUMP_TIME_ERROR = 'Unrecognised format. Try: 1.5 us, 200 ns, 1500000'

/** The number of a time string and how many nanoseconds its unit has: 0 for a
 *  number without a unit. Null if the text is not a time. */
function splitTimeInput(text) {
  // Two characters look like µ: the micro sign and the Greek letter mu.
  const s = String(text ?? '').trim().replace(/[\u00b5\u03bc]/g, 'u')
  const m = TIME_INPUT_RE.exec(s)
  if (!m) return null
  const val = Number.parseFloat(m[1])
  const mult = m[2] ? MULTIPLIERS[m[2][0].toLowerCase()] : 0
  if (!Number.isFinite(val * (mult || 1))) return null
  return { val, mult }
}

/** A time string in nanoseconds; so is a number without a unit. */
export function parseTimeInput(text) {
  const parts = splitTimeInput(text)
  return parts && roundHalfEven(parts.val * (parts.mult || 1))
}

/** A time string in the time unit of the trace. A number without a unit is in
 *  that unit already, like the time stamps of the file. */
export function parseJumpTime(text, timeScale) {
  const parts = splitTimeInput(text)
  if (!parts) return null
  const val = parts.mult
    ? parts.val * parts.mult / (NS_PER_UNIT[timeScale] ?? 1)
    : parts.val
  return Number.isFinite(val) ? roundHalfEven(val) : null
}
