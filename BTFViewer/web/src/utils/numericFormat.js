/**
 * Numeric presentation helpers (Step 3).
 * Lockstep with btf_viewer_pkg/numeric_format.py.
 *
 * Consistent percentile / duration formatting for Statistics tables and reports.
 */
import { formatTimeTrim } from './timeFormat.js'

/** Default decimal places for percentile columns. */
export const PERCENTILE_DECIMALS = 3

/**
 * Format p50/p95/p99/Max style duration values.
 * @param {number|null|undefined} value  Native trace units.
 * @param {string} scale  Trace timeScale.
 * @param {string} [kind] p50 | p95 | p99 | max | avg
 */
/**
 * Python round(): exact halves go to the nearest even integer (desktop parity
 * for integer-rounded statistics such as avg, stddev, tick counts).
 */
export function roundHalfEven(x) {
  const v = Number(x)
  if (!Number.isFinite(v)) return v
  const f = Math.floor(v)
  if (v - f === 0.5) return f % 2 === 0 ? f : f + 1
  return Math.round(v)
}

/** Python's `f"{x:.{digits}f}"`: as toFixed(), but exact halves go to the even digit. */
export function toFixedEven(x, digits) {
  const v = Number(x)
  const text = v.toFixed(digits)
  // toFixed() is exact, so 25 more digits tell a half from its neighbours.
  const long = Math.abs(v).toFixed(digits + 25)
  if (!/50{24}$/.test(long)) return text
  const down = long.slice(0, -25).replace(/\.$/, '')
  return '02468'.includes(down.at(-1)) ? `${v < 0 ? '-' : ''}${down}` : text
}

/** Mimic Python's `f"{value:g}"` (6 significant digits, switches to
 * scientific notation outside the fixed-point exponent range), so
 * non-integer averages/min/max/p95 render the same on desktop and web. */
export function formatGeneral(value, precision = 6) {
  if (value === 0) return '0'
  const sign = value < 0 ? '-' : ''
  const abs = Math.abs(value)
  const [mantissaRaw, expRaw] = abs.toExponential(precision - 1).split('e')
  // The exponent of the rounded value: 999999.5 is 1e+06.
  const e = parseInt(expRaw, 10)
  const trimZeros = s => (s.includes('.') ? s.replace(/0+$/, '').replace(/\.$/, '') : s)
  if (e < -4 || e >= precision) {
    return `${sign}${trimZeros(mantissaRaw)}e${e < 0 ? '-' : '+'}${String(Math.abs(e)).padStart(2, '0')}`
  }
  return sign + trimZeros(toFixedEven(abs, Math.max(0, precision - 1 - e)))
}

export function formatPercentile(value, scale, kind = '') {
  if (value == null) return '—'
  const v = Number(value)
  if (!Number.isFinite(v)) return '—'
  const k = String(kind || '').toLowerCase()
  if (k === 'max') return formatTimeTrim(v, scale)
  return formatTimeTrim(v, scale)
}

/** Right-align CSS class token for numeric table cells. */
export const NUMERIC_CELL_CLASS = 'num-cell'

/** Format a plain ratio as percentage with one decimal. */
export function formatRatioPct(ratio) {
  if (ratio == null) return '—'
  const v = Number(ratio)
  if (!Number.isFinite(v)) return '—'
  return `${(v * 100).toFixed(1)}%`
}

/** Format CPU utilisation 0–100 with consistent precision. */
export function formatCpuPct(pct) {
  if (pct == null) return '—'
  const v = Number(pct)
  if (!Number.isFinite(v)) return '—'
  if (v >= 99.95) return '100%'
  if (v < 0.05 && v > 0) return '<0.1%'
  return `${v.toFixed(1)}%`
}

/**
 * Build an HTML table cell with numeric alignment.
 * @param {string} text
 * @param {string} [title]
 */
export function numericCellHtml(text, title = '') {
  const t = title ? ` title="${String(title).replace(/"/g, '&quot;')}"` : ''
  return `<td class="${NUMERIC_CELL_CLASS}"${t}>${text}</td>`
}

/**
 * Compare-friendly signed delta (Compare regression/improvement columns).
 * @param {number} delta  Native units; positive = regressed (worse).
 * @param {string} scale
 */
export function formatSignedDelta(delta, scale) {
  const v = Number(delta)
  if (!Number.isFinite(v) || v === 0) return '—'
  const sign = v > 0 ? '+' : '−'
  return `${sign}${formatTimeTrim(Math.abs(v), scale)}`
}
