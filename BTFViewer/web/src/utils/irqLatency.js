/**
 * Interrupt latency STI summaries — parity with parser.interrupt_latency_rows.
 * Duration comes from the note (ticks / Hz), not from the later trace-write marker.
 */
import { nsToTraceUnits } from './timeFormat.js'

const NOTE_RE = /^irq:(\d+) ticks:(\d+) hz:(\d+)$/
const CORE_RE = /^Core_(\d+)$/
const U32_MAX = 0xffffffff

export function formatInterruptLatencyNs(ns) {
  const value = Number(ns)
  if (!Number.isFinite(value)) return '—'
  if (value < 1000) return `${Math.round(value)} ns`
  if (value < 1_000_000) return `${(value / 1000).toFixed(2)} us`
  return `${(value / 1_000_000).toFixed(3)} ms`
}

function nearestRankIndex(n, p) {
  return Math.min(n - 1, Math.max(0, Math.ceil(p * n) - 1))
}

function coreSortKey(core) {
  const match = CORE_RE.exec(String(core || ''))
  return match ? Number(match[1]) : 1e9
}

function interruptLatencyEvents(trace) {
  return (trace?.stiEvents || []).filter(ev => String(ev.target || '') === 'interrupt_latency')
}

function interruptLatencyInScope(time, lo, hi) {
  if (lo != null && time < lo) return false
  if (hi != null && time > hi) return false
  return true
}

function parseInterruptLatencySample(ev) {
  const event = String(ev?.event || '').trim()
  if (event && event !== 'trigger') return null
  const core = String(ev?.core || '')
  const coreMatch = CORE_RE.exec(core)
  if (!coreMatch) return null
  const coreId = Number(coreMatch[1])
  if (!(coreId >= 0 && coreId <= 127)) return null
  const match = NOTE_RE.exec(String(ev?.note || '').trim())
  if (!match) return null
  const irq = Number(match[1])
  const ticks = Number(match[2])
  const hz = Number(match[3])
  if (!(irq <= U32_MAX && ticks <= U32_MAX && hz > 0 && hz <= U32_MAX)) return null
  return {
    time: Number(ev.time),
    core,
    irq,
    ticks,
    hz,
    ns: ticks * 1_000_000_000 / hz,
  }
}

export function formatInterruptLatencyRejected(rejected) {
  const count = Number(rejected) || 0
  if (count <= 0) return ''
  const noun = count === 1 ? 'row' : 'rows'
  return `Warning: ${count} malformed interrupt latency ${noun} excluded.`
}

export function interruptLatencyRejectedCount(trace, lo = null, hi = null) {
  let rejected = 0
  for (const ev of interruptLatencyEvents(trace)) {
    const time = Number(ev.time)
    if (!interruptLatencyInScope(time, lo, hi)) continue
    if (!parseInterruptLatencySample(ev)) rejected += 1
  }
  return rejected
}

export function interruptLatencyRows(trace, lo = null, hi = null) {
  const groups = new Map()
  for (const ev of interruptLatencyEvents(trace)) {
    const sample = parseInterruptLatencySample(ev)
    if (!sample) continue
    if (!interruptLatencyInScope(sample.time, lo, hi)) continue
    const key = `${sample.core}\0${sample.irq}`
    const bucket = groups.get(key)
    if (bucket) bucket.push(sample)
    else groups.set(key, [sample])
  }
  const rows = []
  for (const [key, samples] of groups.entries()) {
    const [core, irqText] = key.split('\0')
    const values = samples.map(sample => sample.ns).sort((a, b) => a - b)
    const n = values.length
    let worst = samples[0]
    for (const sample of samples) {
      if (sample.ns > worst.ns || (sample.ns === worst.ns && sample.time > worst.time)) {
        worst = sample
      }
    }
    rows.push({
      core,
      irq: Number(irqText),
      count: n,
      minNs: values[0],
      avgNs: values.reduce((sum, value) => sum + value, 0) / n,
      p50Ns: values[nearestRankIndex(n, 0.50)],
      p95Ns: values[nearestRankIndex(n, 0.95)],
      p99Ns: values[nearestRankIndex(n, 0.99)],
      maxNs: values[n - 1],
      jitterNs: values[n - 1] - values[0],
      worstTime: worst.time,
      hz: samples[0].hz,
    })
  }
  rows.sort((a, b) => coreSortKey(a.core) - coreSortKey(b.core) || a.core.localeCompare(b.core) || a.irq - b.irq)
  return rows
}

export function interruptLatencySummary(rows) {
  if (!rows || !rows.length) return null
  let worst = rows[0]
  for (const row of rows) {
    if (row.maxNs > worst.maxNs
        || (row.maxNs === worst.maxNs && row.p99Ns > worst.p99Ns)
        || (row.maxNs === worst.maxNs && row.p99Ns === worst.p99Ns && row.count > worst.count)) {
      worst = row
    }
  }
  return {
    groups: rows.length,
    samples: rows.reduce((sum, row) => sum + row.count, 0),
    worstCore: worst.core,
    worstIrq: worst.irq,
    worstMaxNs: worst.maxNs,
    worstP99Ns: worst.p99Ns,
    worstJitterNs: worst.jitterNs,
    worstTime: worst.worstTime,
    minNs: Math.min(...rows.map(row => row.minNs)),
  }
}

export function irqLatencyPlotKey(core, irq) {
  return `${core}|${Number(irq)}`
}

export function parseIrqLatencyPlotKey(key) {
  const text = String(key || '')
  const idx = text.lastIndexOf('|')
  if (idx <= 0) return null
  const irq = Number(text.slice(idx + 1))
  if (!Number.isFinite(irq)) return null
  return { core: text.slice(0, idx), irq }
}

export function interruptLatencyPlotPoints(trace, core, irq, lo = null, hi = null) {
  const scale = trace?.timeScale || 'ns'
  const points = []
  for (const ev of interruptLatencyEvents(trace)) {
    const sample = parseInterruptLatencySample(ev)
    if (!sample) continue
    if (!interruptLatencyInScope(sample.time, lo, hi)) continue
    if (sample.core !== String(core)) continue
    if (sample.irq !== Number(irq)) continue
    points.push({
      xNs: sample.time,
      yValue: nsToTraceUnits(sample.ns, scale),
      payload: sample.time,
    })
  }
  points.sort((a, b) => a.xNs - b.xNs)
  return points
}
