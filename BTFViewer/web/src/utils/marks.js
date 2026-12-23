/**
 * Marks of a trace: bookmarks, annotations and measurements, in one list.
 *
 *   { id, ns, label, type: 'bookmark' | 'annotation' }
 *   { id, ns, end, label, type: 'measurement', row }
 *
 * `row` is the row a measurement was drawn on, in the form all three viewers
 * share: `task:<task>`, `core:<core>`, `sub:<core>:<task>` (a task below an
 * expanded core), `tag:<channel>` or `interval:<id>`; a task is `Name[id]`.
 */

/** Kind of a mark; one of an unknown type counts as a bookmark. */
export function markKind(mark) {
  return mark?.type === 'annotation' || mark?.type === 'measurement' ? mark.type : 'bookmark'
}

/** A mark as read from a file, cleaned up; null when it cannot be used. */
export function sanitizeMark(m) {
  if (!m || typeof m !== 'object') return null
  const id = Number.parseInt(m.id, 10)
  const ns = Number.parseInt(m.ns, 10)
  if (!Number.isFinite(id) || !Number.isFinite(ns)) return null
  const mark = { id, ns, label: String(m.label ?? ''), type: markKind(m) }
  if (mark.type !== 'measurement') return mark
  const end = Number.parseInt(m.end, 10)
  if (!Number.isFinite(end)) return null
  return {
    ...mark, ns: Math.min(ns, end), end: Math.max(ns, end), row: String(m.row ?? ''),
  }
}
