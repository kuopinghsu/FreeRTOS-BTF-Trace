/**
 * Outliers whose jump marks both ends — parity with desktop `_plot_point_endpoints`.
 * @returns {{ startNs: number, stopNs: number } | null}
 */
export function plotPointEndpoints(kind, payload) {
  if ((kind === 'priority' || kind === 'sync_hold') && payload?.startNs != null && payload?.stopNs != null) {
    return { startNs: payload.startNs, stopNs: payload.stopNs }
  }
  return null
}

/**
 * The slice to highlight for a clicked point. A response or a mutex wait is not
 * a slice itself: it is the one that completes the response, or the one in
 * which the waiter goes on (as Off-CPU Gap takes the slice after the gap).
 */
export function plotPointSegment(trace, kind, payload) {
  if (payload?.start == null || kind === 'interval' || kind === 'priority') return null
  if (payload.end != null) return payload
  const waiter = payload.waiter_mk
  let found = null
  for (const seg of trace?.segByMergeKey?.get(waiter ?? payload.mk) || []) {
    const reached = waiter != null ? seg.end > payload.stop : seg.end >= payload.stop
    if (reached && (!found || seg.start < found.start)) found = seg
  }
  return found
}

export function plotPointEndpointNotes(note) {
  return [`${note} — start`, `${note} — end`]
}
