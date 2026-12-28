/**
 * *stored* with the fields that differ between *last* and *now*. Several
 * windows of the app share one storage: each one writes only what it changed.
 */
export function mergeChanged(stored, last, now) {
  const out = { ...stored }
  for (const key of Object.keys(now)) {
    if (!(key in out) || JSON.stringify(now[key]) !== JSON.stringify(last?.[key])) out[key] = now[key]
  }
  return out
}
