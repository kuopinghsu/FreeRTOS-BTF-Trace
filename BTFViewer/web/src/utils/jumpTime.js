/**
 * Jump-to-Time input parsing — 1:1 port of desktop
 * `btf_viewer_pkg/stats._parse_time_input`.
 *
 * Accepts "1234", "1.5 us", "200ns", "2.5 ms", "0.001 s", "1e3", "5u", "3m",
 * "2 µs" (case-insensitive, optional space). A bare number is nanoseconds.
 * Returns an integer (Python round(): half to even) or null.
 */
import { roundHalfEven } from './numericFormat.js'

const TIME_INPUT_RE = /^([+-]?\d+(?:\.\d*)?(?:e[+-]?\d+)?)\s*(ns?|us?|µs?|ms?|s)?$/i
const MULTIPLIERS = { n: 1, u: 1_000, 'µ': 1_000, m: 1_000_000, s: 1_000_000_000 }

export const JUMP_TIME_LABEL = 'Enter a time value (e.g. 1.5 µs, 200 ns, 0.001 ms):'
export const JUMP_TIME_PLACEHOLDER = 'e.g. 1.5 us  or  1500 ns'
export const JUMP_TIME_ERROR = 'Unrecognised format. Try: 1.5 us, 200 ns, 1500000'

export function parseTimeInput(text) {
  const s = String(text ?? '').trim()
  const m = TIME_INPUT_RE.exec(s)
  if (!m) return null
  const val = Number.parseFloat(m[1])
  if (!Number.isFinite(val)) return null
  let unit = (m[2] || 'ns').toLowerCase()
  if (unit.endsWith('s') && unit.length > 1) unit = unit.replace(/s+$/, '')
  const mult = MULTIPLIERS[unit ? unit[0] : 'n'] ?? 1
  return roundHalfEven(val * mult)
}
