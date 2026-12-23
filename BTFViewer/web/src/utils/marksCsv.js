/** Export / import of the marks as CSV (same columns as the desktop apps). */
import { formatTime } from './timeFormat.js'
import { markKind } from './marks.js'

const MAX_MARKS_CSV_ROWS = 100_000

/**
 * Parse a single CSV row, correctly handling quoted fields (including embedded
 * commas and escaped double-quotes "").
 */
function parseCSVRow(line) {
  const fields = []
  let i = 0
  while (i <= line.length) {
    if (i === line.length) { fields.push(''); break }
    if (line[i] === '"') {
      i++ // skip opening quote
      let val = ''
      while (i < line.length) {
        if (line[i] === '"') {
          if (line[i + 1] === '"') { val += '"'; i += 2 } // escaped quote
          else { i++; break }                              // closing quote
        } else {
          val += line[i++]
        }
      }
      fields.push(val)
      if (line[i] === ',') i++ // skip field separator
      else break               // last quoted field – stop without extra empty entry
    } else {
      const end = line.indexOf(',', i)
      if (end === -1) { fields.push(line.slice(i)); break }
      fields.push(line.slice(i, end))
      i = end + 1
    }
  }
  return fields
}

/** Convert a value from one timescale to another (both in { 'ns','us','ms','s' }). */
function convertTimeScale(value, fromScale, toScale) {
  if (fromScale === toScale) return value
  // Convert to nanoseconds first, then to target
  const toNs = { ns: 1, us: 1e3, ms: 1e6, s: 1e9 }
  const fromNs = toNs[fromScale] ?? 1
  const destNs = toNs[toScale]  ?? 1
  return value * fromNs / destNs
}

export function marksToCsv(marks, timeScale, timeDecimals) {
  const fmt = v => formatTime(v, timeScale, timeDecimals)
  // end, duration, row: of measurements ("end" counts like column 3).
  const rows = [['type', 'time', timeScale, 'label', 'end', 'duration', 'row']]
  for (const m of marks) {
    rows.push([
      markKind(m), fmt(m.ns), m.ns, m.label || '',
      ...(m.type === 'measurement' ? [m.end, fmt(m.end - m.ns), m.row || ''] : ['', '', '']),
    ])
  }
  return rows.map(r => r.map(v => `"${String(v).replace(/"/g, '""')}"`).join(',')).join('\n')
}

/** The marks of a CSV file, without ids, their times in *timeScale*. */
export function marksFromCsv(text, timeScale) {
  const lines = text.split(/\r?\n/).filter(l => l.trim())
  // Header row: the 3rd column names its timescale.
  const headerCols = parseCSVRow((lines[0] || '').replace(/^\uFEFF/, ''))
  const hasHeader = headerCols[0]?.toLowerCase() === 'type'
  const csvScale = hasHeader ? (headerCols[2]?.toLowerCase() || timeScale) : timeScale
  const startIdx = hasHeader ? 1 : 0
  const maxRows = Math.min(lines.length, startIdx + MAX_MARKS_CSV_ROWS)
  if (lines.length - startIdx > MAX_MARKS_CSV_ROWS) {
    console.warn(`Marks CSV truncated to ${MAX_MARKS_CSV_ROWS} rows`)
  }
  const imported = []
  for (let i = startIdx; i < maxRows; i++) {
    const cols = parseCSVRow(lines[i])
    // Expected cols: type, time, <scale>, label, then of measurements: end, duration, row
    const type = markKind({ type: (cols[0] || '').trim().toLowerCase() })
    const raw = parseFloat(cols[2])
    if (isNaN(raw)) continue
    const ns = convertTimeScale(raw, csvScale, timeScale)
    const mark = { ns, label: cols[3] || '', type }
    if (type === 'measurement') {
      const rawEnd = parseFloat(cols[4])
      if (isNaN(rawEnd)) continue
      const end = convertTimeScale(rawEnd, csvScale, timeScale)
      Object.assign(mark, {
        ns: Math.min(ns, end), end: Math.max(ns, end), row: (cols[6] || '').trim(),
      })
    }
    imported.push(mark)
  }
  return imported
}
