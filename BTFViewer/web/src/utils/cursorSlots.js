/**
 * Cursor list model — desktop `scene._cursor_times` parity.
 *
 * Desktop keeps a compact list: removing a cursor closes the gap, so the
 * remaining cursors renumber (C1, C2, … stay contiguous) and a new cursor is
 * appended at the end. The web keeps a fixed-length array padded with `null`
 * (consumers rely on that shape); these helpers keep every placed cursor at the
 * front, in desktop order, with all `null`s at the end.
 */

/** Placed cursors first (original order), then `null` up to `length`. */
export function compactCursorSlots(cursors, length = (cursors || []).length) {
  const placed = (cursors || []).filter(c => c != null)
  const out = placed.slice(0, Math.max(0, length))
  while (out.length < length) out.push(null)
  return out
}

/** Remove the cursor at `idx` and close the gap (desktop remove_cursor_at_index). */
export function removeCursorSlot(cursors, idx) {
  const arr = [...(cursors || [])]
  if (idx < 0 || idx >= arr.length || arr[idx] == null) return compactCursorSlots(arr)
  arr.splice(idx, 1)
  arr.push(null)
  return compactCursorSlots(arr)
}
