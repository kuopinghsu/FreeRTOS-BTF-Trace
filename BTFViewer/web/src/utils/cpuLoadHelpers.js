/** CPU load graph helpers (parity with desktop _CpuLoadGraph). */

import {
  CPU_LOAD_COLLAPSED_H,
  CPU_LOAD_MAX_VISIBLE_ROWS,
  CPU_LOAD_PANE_CHROME_H,
  CPU_LOAD_PANE_MAX_H,
  CPU_LOAD_PANE_MIN_H,
  CPU_LOAD_ROW_GAP,
  CPU_LOAD_ROW_H,
} from '../config.js'
import { getTimelineLayout } from './timelineLayout.js'
import { coreViewTaskFilterActive, filteredCoreViewTasks } from './taskFilter.js'

export {
  CPU_LOAD_COLLAPSED_H,
  CPU_LOAD_MAX_VISIBLE_ROWS,
  CPU_LOAD_PANE_CHROME_H,
  CPU_LOAD_PANE_MAX_H,
  CPU_LOAD_PANE_MIN_H,
  CPU_LOAD_ROW_GAP,
  CPU_LOAD_ROW_H,
}

/** Fit the largest readable grid-label set above its grid lines. */
export function cpuLoadGridLabels(height, uiFontSize) {
  // Match --type-micro and allow room for the monospace font's full line box.
  const labelHeight = Math.max(10, uiFontSize * 0.84) * 1.2
  const halfLabel = labelHeight / 2
  const sets = [[0, 25, 50, 75], [0, 50], [50], [25], [0]]
  for (const set of sets) {
    const labels = set.map(pct => ({
      pct,
      label: String(pct),
      y: height * (1 - pct / 100) - 2 - halfLabel,
    }))
    if (labels.every(({ y }, i) => (
      y - halfLabel >= 0 && y + halfLabel <= height
      && (i === 0 || labels[i - 1].y - y >= labelHeight + 1)
    ))) return labels
  }
  return []
}

export function cpuLoadRowsViewportHeight(
  visibleRows = CPU_LOAD_MAX_VISIBLE_ROWS,
  allExpanded = true,
  rowH = getTimelineLayout().cpuLoadRowH,
) {
  const vis = Math.max(1, visibleRows)
  const h = allExpanded ? rowH : CPU_LOAD_COLLAPSED_H
  return vis * h + Math.max(0, vis - 1) * CPU_LOAD_ROW_GAP
}

/** Max pane height for up to CPU_LOAD_MAX_VISIBLE_ROWS at the configured row height. */
export function cpuLoadPaneMaxH(rowH = getTimelineLayout().cpuLoadRowH) {
  return CPU_LOAD_PANE_CHROME_H + cpuLoadRowsViewportHeight(CPU_LOAD_MAX_VISIBLE_ROWS, true, rowH) + 2
}

export function cpuLoadPaneDefaultH(rowH = getTimelineLayout().cpuLoadRowH) {
  return cpuLoadPaneMaxH(rowH)
}

/** @deprecated use cpuLoadPaneDefaultH() — kept for static default at module load */
export const CPU_LOAD_PANE_DEFAULT_H =
  CPU_LOAD_PANE_CHROME_H + cpuLoadRowsViewportHeight(CPU_LOAD_MAX_VISIBLE_ROWS) + 2

export function cpuLoadRowCount(trace, viewMode, selectedTask, filterOpts = {}) {
  if (!trace) return 0
  const {
    migratedOnlyFilter = false,
    taskFilterKeys = null,
    taskFilterText = '',
    coreFilterKeys = null,
  } = filterOpts
  const filterActive = coreViewTaskFilterActive(migratedOnlyFilter, taskFilterKeys, taskFilterText)
  const totalCores = coreFilterKeys?.length
    ? trace.coreNames?.filter(c => coreFilterKeys.includes(c)).length ?? 0
    : trace.coreNames?.length ?? 0

  if (selectedTask) {
    return totalCores
  }
  if (filterActive && viewMode === 'task') return 1
  if (filterActive && viewMode === 'core') {
    const n = filteredCoreViewTasks(
      trace, migratedOnlyFilter, taskFilterKeys, taskFilterText, coreFilterKeys,
    ).length
    return n > 0 ? n : 0
  }
  if (viewMode === 'task') return 1
  return totalCores
}

/** Per-bin load on one core from filtered tasks (sum of task-on-core bins, capped at 1). */
export function aggregateFilteredTaskCoreBins(taskCoreBins, mergeKeys, core, numBins) {
  if (!mergeKeys?.length || !taskCoreBins || !core) return null
  const out = new Float64Array(numBins)
  let any = false
  for (const mk of mergeKeys) {
    const bins = taskCoreBins[mk]?.[core]
    if (!bins) continue
    any = true
    for (let i = 0; i < numBins; i++) out[i] += bins[i] || 0
  }
  if (!any) return null
  for (let i = 0; i < numBins; i++) out[i] = Math.min(1, out[i])
  return out
}

/** Per-bin system load contributed by *mergeKeys* (sum of task bins / core count). */
export function aggregateFilteredTaskBins(taskBins, mergeKeys, nCores, numBins) {
  if (!mergeKeys?.length || !taskBins) return null
  const out = new Float64Array(numBins)
  let any = false
  for (const mk of mergeKeys) {
    const bins = taskBins[mk]
    if (!bins) continue
    any = true
    for (let i = 0; i < numBins; i++) out[i] += bins[i] || 0
  }
  if (!any) return null
  const div = Math.max(1, nCores)
  for (let i = 0; i < numBins; i++) out[i] = Math.min(1, out[i] / div)
  return out
}

/** Preferred outer pane height — up to 8 visible rows; fewer cores use actual count. */
export function cpuLoadPreferredPaneHeight(
  trace, viewMode, selectedTask, allExpanded = true, filterOpts = {},
) {
  const rowH = getTimelineLayout().cpuLoadRowH
  const n = cpuLoadRowCount(trace, viewMode, selectedTask, filterOpts)
  if (n === 0) return CPU_LOAD_PANE_MIN_H
  const visibleRows = Math.min(n, CPU_LOAD_MAX_VISIBLE_ROWS)
  const rowsH = cpuLoadRowsViewportHeight(visibleRows, allExpanded, rowH)
  const preferred = CPU_LOAD_PANE_CHROME_H + rowsH + 2
  const maxH = cpuLoadPaneMaxH(rowH)
  return Math.max(CPU_LOAD_PANE_MIN_H, Math.min(maxH, preferred))
}

export function binIndicesForNsRange(trace, binW, nsLo, nsHi, numBins) {
  const tMin = trace.timeMin
  let b0 = Math.floor((nsLo - tMin) / binW)
  let b1 = Math.floor((nsHi - tMin) / binW)
  b0 = Math.max(0, Math.min(numBins - 1, b0))
  b1 = Math.max(0, Math.min(numBins - 1, b1))
  if (b1 < b0) [b0, b1] = [b1, b0]
  return { startBin: b0, endBin: b1 }
}

export function avgBinsInRange(bins, startBin, endBin) {
  if (!bins || endBin < startBin) return 0
  let sum = 0
  let count = 0
  for (let i = startBin; i <= endBin; i++) {
    sum += bins[i] || 0
    count++
  }
  return count > 0 ? sum / count : 0
}

export function avgBinsForNsRange(bins, trace, binW, nsLo, nsHi, numBins) {
  const { startBin, endBin } = binIndicesForNsRange(trace, binW, nsLo, nsHi, numBins)
  return avgBinsInRange(bins, startBin, endBin)
}

export function loadAtNs(bins, trace, binW, ns, numBins) {
  if (!bins) return 0
  const { startBin } = binIndicesForNsRange(trace, binW, ns, ns, numBins)
  return bins[startBin] || 0
}

export function getPlacedCursorRange(cursors) {
  const placed = (cursors || []).filter(c => c !== null)
  if (placed.length < 2) return null
  const sorted = [...placed].sort((a, b) => a - b)
  const lo = sorted[0]
  const hi = sorted[sorted.length - 1]
  if (hi <= lo) return null
  return { lo, hi, nCursors: placed.length }
}

export function cursorRangeShade(range, visibleStart, visibleEnd, visibleSpan, plotW) {
  if (!range) return null
  const lo = Math.max(visibleStart, range.lo)
  const hi = Math.min(visibleEnd, range.hi)
  if (hi <= lo) return null
  const x0 = ((lo - visibleStart) / visibleSpan) * plotW
  const x1 = ((hi - visibleStart) / visibleSpan) * plotW
  return { x: x0, width: Math.max(1, x1 - x0) }
}

/** Inline SVG fill for cursor-range shading (domToBlob ignores scoped CSS). */
export function cpuLoadRangeShadePaint(darkMode = true) {
  return darkMode
    ? { fill: '#4499FF', fillOpacity: 0.28 }
    : { fill: '#2A6FB2', fillOpacity: 0.22 }
}
