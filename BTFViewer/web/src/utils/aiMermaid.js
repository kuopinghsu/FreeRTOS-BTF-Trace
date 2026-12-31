/**
 * Mermaid sequence/flowchart subset → SVG.
 * Keep layout rules in sync with btf_viewer_pkg/ai_mermaid.py.
 */

import { btfHighlightHref, btfJumpHref } from './aiTools.js'

const PARTICIPANT_RE = /^(?:participant|actor)\s+(\S+)(?:\s+as\s+(.+))?$/i
// The sender is the shortest match, so the arrow of `H-->>L` keeps its dashes;
// `+` / `-` before the receiver (activation marks) are not part of its name.
const ARROW_RE = /^(\S+?)\s*(-->>|->>|->|--x|-x|-->)\s*[+-]?([^\s+\->:]\S*)\s*:\s*(.*)$/
const NOTE_RE = /^Note\s+(?:over|left of|right of)\s+([^:]+):\s*(.*)$/i
// A flowchart line is `node (link node)*`. A label may be quoted
// (`A["SM[46]"]`) and a square one may hold a task id (`A[SM[46]]`).
// Two-character brackets (`((circle))`, `([stadium])`, `[(database)]`) are
// tried first, and a class (`:::hot`) may follow any of them.
const NODE_RE = new RegExp([
  String.raw`([A-Za-z0-9_]+)\s*(?:`,
  String.raw`\({2,3}("[^"]*"|(?:[^()]|\([^()]*\))+)\){2,3}`,
  String.raw`|\(\[("[^"]*"|(?:[^[\]]|\[[^[\]]*\])+)\]\)`,
  String.raw`|\[\(("[^"]*"|(?:[^()]|\([^()]*\))+)\)\]`,
  String.raw`|\[("[^"]*"|(?:[^[\]]|\[[^[\]]*\])+|[^\]]+)\]`,
  String.raw`|\(("[^"]*"|[^)]+)\)`,
  String.raw`|\{\{("[^"]*"|[^}]+)\}\}`,
  String.raw`|\{("[^"]*"|[^}]+)\})?\s*`,
  String.raw`(?::::[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*\s*)?`,
].join(''), 'y')
const FLOW_AND_RE = /&\s*/y
// Supports A --> B, A -->|lab| B, and A -- lab --> B (models often emit the last).
const LINK_RE = /(?:(?:-->|-\.->|==>|---)(?:\s*\|([^|]+)\|)?|--\s+(.+?)\s+-->)\s*/y
// A line with a link, whether or not `flowLine` can read it.
const FLOW_ARROW_RE = /^[^\s-].*?(?:-->|\.->|==>|---|--[xo]\s|~~~)/
const FLOW_KEYWORD_RE = /^(?:subgraph|style|classdef|class|linkstyle|click|direction)\s/i

const JUMP_RE = /jump:([0-9]+(?:\.[0-9]+)?)/g
const GRAPH_NODE_ID_RE = /^[A-Za-z]\d{0,3}$/
const TASK_ID_RE = /\[[0-9]+\]|\[[0-9a-fA-FxX]+\]/
const CORE_LABEL_RE = /^Core[_\s]?\d+$/i
const TASK_TOKEN_RE = /^[A-Za-z][A-Za-z0-9_.-]{0,47}$/

/** Highlight target when *label* can resolve to a task or core (not finding prose). */
export function actionableDiagramHighlight(label) {
  let text = String(label || '').replace(/jump:([0-9]+(?:\.[0-9]+)?)/g, '').trim()
  text = text.replace(/\s+/g, ' ').replace(/^[ ·,-]+|[ ·,-]+$/g, '')
  if (!text || GRAPH_NODE_ID_RE.test(text)) return null
  if (TASK_ID_RE.test(text)) return text
  if (CORE_LABEL_RE.test(text)) return text
  if (text.includes(' ') || text.length > 48) return null
  if (TASK_TOKEN_RE.test(text)) return text
  return null
}

/** SVG fills/strokes for evidence-graph and investigation-tree diagrams. */
export function mermaidPalette(dark = true) {
  if (dark) {
    return {
      bg: '#12161d',
      lane: '#3a4658',
      nodeFill: '#1e3348',
      nodeStroke: '#5b9bd5',
      nodeText: '#dbe2ea',
      edge: '#5b9bd5',
      edgeLabel: '#c5d0dc',
      arrow: '#6fbf9a',
      msg: '#a8b4c4',
      noteFill: '#2a2418',
      noteStroke: '#c9a227',
      noteText: '#e6d48a',
    }
  }
  return {
    bg: '#F7F9FC',
    lane: '#C0C8D4',
    nodeFill: '#E8F1FA',
    nodeStroke: '#0066CC',
    nodeText: '#1E1E1E',
    edge: '#0066CC',
    edgeLabel: '#333333',
    arrow: '#166534',
    msg: '#444444',
    noteFill: '#FFF8E6',
    noteStroke: '#9a4d00',
    noteText: '#5c3d00',
  }
}

function esc(text) {
  return String(text || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

/** A label without its quotes and line-break tags. */
function plainLabel(text) {
  let s = String(text || '').trim()
  if (s.length >= 2 && s.startsWith('"') && s.endsWith('"')) s = s.slice(1, -1)
  return s.replace(/<br\s*\/?>/gi, ' ').trim()
}

/** `{ nodes: [{ id, label }], edges: [{ src, dst, label }] }` of one flowchart
 *  line; both empty when the line is neither a node nor a chain of links. */
function flowLine(line) {
  const none = { nodes: [], edges: [] }
  const nodes = []
  const edges = []
  // `A & B --> C & D` links every node of one group to every node of the next.
  let before = []
  let group = []
  let link = ''
  let pos = 0
  for (;;) {
    NODE_RE.lastIndex = pos
    const nm = NODE_RE.exec(line)
    if (!nm) return none
    nodes.push({ id: nm[1], label: plainLabel(nm.slice(2).find(Boolean)) })
    group.push(nm[1])
    pos = NODE_RE.lastIndex
    FLOW_AND_RE.lastIndex = pos
    if (FLOW_AND_RE.test(line)) {
      pos = FLOW_AND_RE.lastIndex
      continue
    }
    for (const src of before) for (const dst of group) edges.push({ src, dst, label: link })
    if (pos >= line.length) break
    LINK_RE.lastIndex = pos
    const lm = LINK_RE.exec(line)
    if (!lm) return none
    link = plainLabel(lm[1] || lm[2])
    before = group
    group = []
    pos = LINK_RE.lastIndex
  }
  if (!edges.length && nodes[0].id === 'end' && !nodes[0].label) return none // closes a subgraph
  return { nodes, edges }
}

function noteBoxW(note) {
  return Math.min(200, 16 + 6 * Math.min(String(note || '').length, 36))
}

export function wrapNodeLabel(label, maxChars = 22) {
  const text = String(label || '').replace(/\s+/g, ' ').trim()
  if (!text) return ['']
  const lines = []
  let cur = ''
  const flush = () => {
    if (cur) {
      lines.push(cur)
      cur = ''
    }
  }
  for (let word of text.split(' ')) {
    while (word.length > maxChars) {
      const room = maxChars - (cur.length + (cur ? 1 : 0))
      const take = room < 1 ? maxChars : room
      if (room < 1) flush()
      if (cur) cur += ' '
      cur += word.slice(0, take)
      word = word.slice(take)
      flush()
    }
    if (!word) continue
    const trial = cur ? `${cur} ${word}` : word
    if (trial.length <= maxChars) cur = trial
    else {
      flush()
      cur = word
    }
  }
  flush()
  return lines.length ? lines : ['']
}

function nodeBoxSize(label) {
  const lines = wrapNodeLabel(label)
  const longest = lines.reduce((m, ln) => Math.max(m, ln.length), 0)
  const bw = Math.max(72, Math.min(156, 14 + 6.6 * longest))
  const bh = 10 * 2 + 14 * Math.max(lines.length, 1)
  return { bw, bh, lines }
}

function nodeRayR(bw, bh, ux, uy) {
  const hw = bw / 2 + 2
  const hh = bh / 2 + 2
  const denom = Math.hypot(ux * hh, uy * hw) || 1
  return (hw * hh) / denom
}

/** Triangle at (x2,y2). Qt paints SVG <marker> as a stray blob at the origin. */
function svgArrowhead(x1, y1, x2, y2, color, size = 8) {
  const dx = x2 - x1
  const dy = y2 - y1
  const length = Math.hypot(dx, dy) || 1
  const ux = dx / length
  const uy = dy / length
  const bx = x2 - ux * size
  const by = y2 - uy * size
  const px = -uy * size * 0.45
  const py = ux * size * 0.45
  return `<polygon points="${x2.toFixed(1)},${y2.toFixed(1)} ${(bx + px).toFixed(1)},${(by + py).toFixed(1)} ${(bx - px).toFixed(1)},${(by - py).toFixed(1)}" fill="${color}"/>`
}

export function extractMermaidFences(text) {
  const out = []
  const lines = String(text || '').replace(/\r\n/g, '\n').split('\n')
  let i = 0
  while (i < lines.length) {
    const stripped = lines[i].trim()
    if (stripped.startsWith('```')) {
      const lang = stripped.slice(3).trim().toLowerCase()
      i += 1
      const body = []
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        body.push(lines[i])
        i += 1
      }
      if (i < lines.length) i += 1
      if (lang === 'mermaid') out.push(body.join('\n').trim())
      continue
    }
    i += 1
  }
  return out
}

export function mermaidLinkTargets(source) {
  const found = []
  const seen = new Set()
  const src = String(source || '')
  const addHl = (raw) => {
    const label = actionableDiagramHighlight(raw)
    const key = `hl:${label}`
    if (!label || seen.has(key)) return
    seen.add(key)
    found.push({ kind: 'highlight', value: label })
  }
  JUMP_RE.lastIndex = 0
  let m
  while ((m = JUMP_RE.exec(src))) {
    const key = `jump:${m[1]}`
    if (!seen.has(key)) {
      seen.add(key)
      found.push({ kind: 'jump', value: m[1] })
    }
  }
  for (const line of src.split('\n')) {
    const s = line.trim().replace(/;$/, '')
    const low = s.toLowerCase()
    if (!s || low.startsWith('graph ') || low.startsWith('flowchart ')
      || low.startsWith('sequencediagram') || s.startsWith('%%')) continue
    const pm = PARTICIPANT_RE.exec(s)
    if (pm) {
      addHl(plainLabel(pm[2]) || pm[1] || '')
      continue
    }
    for (const n of flowLine(s).nodes) addHl(n.label)
  }
  return found
}

export function mermaidNodeAction(label) {
  const text = String(label || '').trim()
  const m = /jump:([0-9]+(?:\.[0-9]+)?)/.exec(text)
  if (m) return { kind: 'jump', value: m[1] }
  return { kind: 'highlight', value: text }
}

function nodeHrefAttrs(label, interactive) {
  if (!interactive) return ''
  const { kind, value } = mermaidNodeAction(label)
  if (kind === 'jump') {
    return ` href="${esc(btfJumpHref(value))}" data-jump="${esc(value)}"`
  }
  return ` href="${esc(btfHighlightHref(value))}" data-highlight="${esc(value)}"`
}

export function mermaidHitRegions(source) {
  const text = String(source || '').trim()
  if (!text) return []
  let first = ''
  for (const line of text.split('\n')) {
    const s = line.trim()
    if (s && !s.startsWith('%%')) {
      first = s.toLowerCase()
      break
    }
  }
  if (first.startsWith('sequencediagram')) return sequenceHits(text)
  if (first.startsWith('graph ') || first.startsWith('flowchart ')) return flowchartHits(text)
  return []
}

export function hitTestMermaid(source, localX, localY, scale = 1) {
  const sx = Number(scale) > 0 ? Number(scale) : 1
  const px = Number(localX)
  const py = Number(localY)
  for (const hit of mermaidHitRegions(source)) {
    const x = hit.x * sx
    const y = hit.y * sx
    const w = hit.w * sx
    const h = hit.h * sx
    if (px >= x && px <= x + w && py >= y && py <= y + h) {
      return { kind: hit.kind, value: hit.value }
    }
  }
  return null
}

export function mermaidToSvg(source, { interactive = true, dark = true } = {}) {
  const text = String(source || '').trim()
  if (!text) return ''
  let first = ''
  for (const line of text.split('\n')) {
    const s = line.trim()
    if (s && !s.startsWith('%%')) {
      first = s.toLowerCase()
      break
    }
  }
  if (first.startsWith('sequencediagram')) return sequenceSvg(text, interactive, dark)
  if (first.startsWith('graph ') || first.startsWith('flowchart ')) {
    return flowchartSvg(text, interactive, dark)
  }
  return ''
}

function svgDataUri(svg) {
  const bytes = new TextEncoder().encode(svg)
  let bin = ''
  bytes.forEach((b) => { bin += String.fromCharCode(b) })
  const b64 = typeof btoa === 'function' ? btoa(bin) : Buffer.from(svg, 'utf8').toString('base64')
  return `data:image/svg+xml;base64,${b64}`
}

export function mermaidBlockHtml(source, { inlineSvg = true, zoomable = true, dark = true } = {}) {
  const svg = mermaidToSvg(source, { interactive: inlineSvg, dark })
  if (!svg) {
    return `<pre><code class="language-mermaid">${esc(source)}</code></pre>`
  }
  let body = inlineSvg
    ? `<div class="ai-mermaid-svg">${svg}</div>`
    : `<img class="ai-mermaid-img" alt="mermaid diagram" src="${svgDataUri(svg)}">`
  if (zoomable) {
    // A wrapping <a> would nest inside node <a href="btfhighlight:…"> (invalid HTML)
    // and browsers drop the inner highlight links.
    body = `<div class="ai-mermaid-zoom" title="Open larger view">${body}</div>`
  }
  const links = linkRowHtml(source)
  return `<div class="ai-mermaid">${body}${links}</div>`
}

function linkRowHtml(source) {
  const parts = []
  for (const { kind, value } of mermaidLinkTargets(source)) {
    const e = esc(value)
    if (kind === 'jump') {
      parts.push(`<a href="${btfJumpHref(value)}" class="ai-jump" data-jump="${e}">jump:${e}</a>`)
    } else {
      parts.push(`<a href="${btfHighlightHref(value)}" class="ai-hl" data-highlight="${e}">${e}</a>`)
    }
  }
  if (!parts.length) return ''
  return `<p class="ai-mermaid-links">${parts.join(' · ')}</p>`
}

function parseSequence(source) {
  const participants = []
  const index = new Map()
  const rows = []

  function ensure(pid, label) {
    const key = String(pid || '').trim()
    if (!key) return
    if (!index.has(key)) {
      index.set(key, participants.length)
      participants.push({ id: key, label: String(label || key).trim() || key })
    } else if (label) {
      participants[index.get(key)].label = String(label).trim() || participants[index.get(key)].label
    }
  }

  for (const raw of source.split('\n')) {
    const line = raw.trim()
    if (!line || line.toLowerCase() === 'sequencediagram' || line.toLowerCase() === 'autonumber') continue
    if (line.toLowerCase().startsWith('title ')) continue
    const pm = PARTICIPANT_RE.exec(line)
    if (pm) {
      ensure(pm[1], plainLabel(pm[2]))
      continue
    }
    const am = ARROW_RE.exec(line)
    if (am) {
      ensure(am[1])
      ensure(am[3])
      rows.push({ kind: 'arrow', src: am[1], dst: am[3], arrow: am[2], msg: plainLabel(am[4]) })
      continue
    }
    const nm = NOTE_RE.exec(line)
    if (nm) {
      const who = nm[1].split(',')[0].trim()
      if (!who) continue
      ensure(who)
      rows.push({ kind: 'note', who, note: plainLabel(nm[2]) })
    }
  }
  return { participants, index, rows }
}

function sequenceGeom(source) {
  const parsed = parseSequence(source)
  const { participants, index, rows } = parsed
  if (!participants.length) return null
  const boxW = 120
  const colW = 150
  const top = 32
  const rowH = 40
  let half = boxW / 2
  for (const row of rows) {
    if (row.kind === 'note') half = Math.max(half, noteBoxW(row.note) / 2)
  }
  const pad = half + 16
  const width = pad * 2 + Math.max(participants.length - 1, 0) * colW
  const height = top + 36 + Math.max(rows.length, 1) * rowH + 24
  const xs = participants.map((_, i) => pad + i * colW)
  return { participants, index, rows, boxW, top, rowH, width, height, xs }
}

function sequenceHits(source) {
  const geom = sequenceGeom(source)
  if (!geom) return []
  const { participants, boxW, top, xs } = geom
  return participants.map((p, i) => {
    const act = mermaidNodeAction(p.label)
    return {
      x: xs[i] - boxW / 2, y: top - 14, w: boxW, h: 28,
      kind: act.kind, value: act.value,
    }
  })
}

function sequenceSvg(source, interactive, dark = true) {
  const geom = sequenceGeom(source)
  if (!geom) return ''
  const { participants, index, rows, boxW, top, rowH, width, height, xs } = geom
  const p = mermaidPalette(dark)
  const parts = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${Math.round(width)}" height="${Math.round(height)}" viewBox="0 0 ${Math.round(width)} ${Math.round(height)}" class="ai-mermaid-seq">`,
    `<rect x="0" y="0" width="${Math.round(width)}" height="${Math.round(height)}" fill="${p.bg}"/>`,
  ]
  participants.forEach((part, i) => {
    const x = xs[i]
    const bx = x - boxW / 2
    const href = nodeHrefAttrs(part.label, interactive)
    parts.push(`<line x1="${x}" y1="${top + 22}" x2="${x}" y2="${height - 12}" stroke="${p.lane}" stroke-dasharray="4 3"/>`)
    parts.push(
      `<a${href}><rect x="${bx}" y="${top - 14}" width="${boxW}" height="28" rx="4" fill="${p.nodeFill}" stroke="${p.nodeStroke}"/>`
      + `<text x="${x}" y="${top + 5}" text-anchor="middle" fill="${p.nodeText}" font-size="11" font-family="sans-serif">${esc(part.label.slice(0, 28))}</text></a>`,
    )
  })
  let y = top + 44
  for (const row of rows) {
    if (row.kind === 'arrow') {
      const x1 = xs[index.get(row.src)]
      const x2 = xs[index.get(row.dst)]
      const dashed = row.arrow.startsWith('--') ? ' stroke-dasharray="5 3"' : ''
      const tip = x2 >= x1 ? 8 : -8
      parts.push(`<line x1="${x1}" y1="${y}" x2="${x2 - tip}" y2="${y}" stroke="${p.arrow}" stroke-width="1.4"${dashed}/>`)
      parts.push(svgArrowhead(x1, y, x2, y, p.arrow))
      parts.push(`<text x="${(x1 + x2) / 2}" y="${y - 6}" text-anchor="middle" fill="${p.msg}" font-size="10" font-family="sans-serif">${esc(row.msg.slice(0, 48))}</text>`)
    } else {
      const x = xs[index.get(row.who)]
      const nw = noteBoxW(row.note)
      parts.push(`<rect x="${x - nw / 2}" y="${y - 16}" width="${nw}" height="28" rx="3" fill="${p.noteFill}" stroke="${p.noteStroke}"/>`)
      parts.push(`<text x="${x}" y="${y + 3}" text-anchor="middle" fill="${p.noteText}" font-size="10" font-family="sans-serif">${esc(row.note.slice(0, 40))}</text>`)
    }
    y += rowH
  }
  parts.push('</svg>')
  return parts.join('')
}

function parseFlowchart(source) {
  const nodes = new Map()
  const order = []
  const edges = []

  function addNode(nid, label) {
    const key = String(nid || '').trim()
    if (!key) return
    if (!nodes.has(key)) {
      nodes.set(key, String(label || key).trim() || key)
      order.push(key)
    } else if (label) {
      nodes.set(key, String(label).trim())
    }
  }

  for (const raw of source.split('\n')) {
    const line = raw.trim().replace(/;$/, '')
    if (!line || line.toLowerCase().startsWith('graph ') || line.toLowerCase().startsWith('flowchart ')) continue
    if (line.startsWith('%%') || line.toLowerCase().startsWith('style ')) continue
    const { nodes: found, edges: linked } = flowLine(line)
    if (!found.length && FLOW_ARROW_RE.test(line) && !FLOW_KEYWORD_RE.test(line)) {
      // Better the source than a diagram without this link.
      return { nodes: new Map(), order: [], edges: [] }
    }
    for (const n of found) addNode(n.id, n.label)
    edges.push(...linked)
  }
  return { nodes, order, edges }
}

function flowchartGeom(source) {
  const { nodes, order, edges } = parseFlowchart(source)
  if (!nodes.size) return null
  const sizes = new Map(order.map(nid => [nid, nodeBoxSize(nodes.get(nid))]))
  const cols = Math.min(4, Math.max(1, order.length))
  let maxBw = 0
  for (const nid of order) maxBw = Math.max(maxBw, sizes.get(nid).bw)
  const colW = Math.max(160, maxBw + 24)
  const rowH = new Map()
  order.forEach((nid, i) => {
    const r = Math.floor(i / cols)
    rowH.set(r, Math.max(rowH.get(r) || 0, sizes.get(nid).bh))
  })
  let maxHalf = 40
  for (const nid of order) maxHalf = Math.max(maxHalf, sizes.get(nid).bw / 2)
  const pad = maxHalf + 18
  const top = 36
  const rowCy = new Map()
  let y = top
  const rowCount = rowH.size
  for (let r = 0; r < rowCount; r += 1) {
    const h = rowH.get(r) || 32
    rowCy.set(r, y + h / 2)
    y += h + 28
  }
  const pos = new Map()
  order.forEach((nid, i) => {
    const c = i % cols
    const r = Math.floor(i / cols)
    pos.set(nid, { x: pad + c * colW, y: rowCy.get(r) })
  })
  let right = 0
  for (const nid of order) {
    const { x } = pos.get(nid)
    right = Math.max(right, x + sizes.get(nid).bw / 2)
  }
  return {
    nodes, order, edges, pos, sizes,
    width: right + pad,
    height: y - 28 + 24,
  }
}

function flowchartEdgePaths(geom) {
  const { edges, pos } = geom
  const pairs = new Set(edges.map(e => `${e.src}\0${e.dst}`))
  return edges.map((e) => {
    const a = pos.get(e.src)
    const b = pos.get(e.dst)
    const dx = b.x - a.x
    const dy = b.y - a.y
    const length = Math.hypot(dx, dy) || 1
    const ux = dx / length
    const uy = dy / length
    const nx = -uy
    const ny = ux
    const sep = pairs.has(`${e.dst}\0${e.src}`) ? 12 : 0
    const ox = nx * sep
    const oy = ny * sep
    const srcBox = geom.sizes.get(e.src)
    const dstBox = geom.sizes.get(e.dst)
    const srcR = nodeRayR(srcBox.bw, srcBox.bh, ux, uy)
    const dstR = nodeRayR(dstBox.bw, dstBox.bh, ux, uy)
    const sx = a.x + ux * srcR + ox
    const sy = a.y + uy * srcR + oy
    const ex = b.x - ux * dstR + ox
    const ey = b.y - uy * dstR + oy
    const extra = sep ? 10 : 8
    return {
      sx, sy, ex, ey,
      lx: (sx + ex) / 2 + nx * extra,
      ly: (sy + ey) / 2 + ny * extra,
      label: e.label,
    }
  })
}

function flowchartHits(source) {
  const geom = flowchartGeom(source)
  if (!geom) return []
  return geom.order.map((nid) => {
    const { x, y } = geom.pos.get(nid)
    const label = geom.nodes.get(nid)
    const { bw, bh } = geom.sizes.get(nid)
    const act = mermaidNodeAction(label)
    return {
      x: x - bw / 2, y: y - bh / 2, w: bw, h: bh,
      kind: act.kind, value: act.value,
    }
  })
}

function flowchartSvg(source, interactive, dark = true) {
  const geom = flowchartGeom(source)
  if (!geom) return ''
  const { nodes, order, pos, width, height } = geom
  const pal = mermaidPalette(dark)
  const parts = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${Math.round(width)}" height="${Math.round(height)}" viewBox="0 0 ${Math.round(width)} ${Math.round(height)}" class="ai-mermaid-flow">`,
    `<rect x="0" y="0" width="${Math.round(width)}" height="${Math.round(height)}" fill="${pal.bg}"/>`,
  ]
  for (const edge of flowchartEdgePaths(geom)) {
    parts.push(`<line x1="${edge.sx.toFixed(1)}" y1="${edge.sy.toFixed(1)}" x2="${edge.ex.toFixed(1)}" y2="${edge.ey.toFixed(1)}" stroke="${pal.edge}" stroke-width="1.3"/>`)
    parts.push(svgArrowhead(edge.sx, edge.sy, edge.ex, edge.ey, pal.edge))
    if (edge.label) {
      parts.push(`<text x="${edge.lx.toFixed(1)}" y="${edge.ly.toFixed(1)}" text-anchor="middle" fill="${pal.edgeLabel}" font-size="10" font-family="sans-serif">${esc(String(edge.label).slice(0, 16))}</text>`)
    }
  }
  for (const nid of order) {
    const { x, y } = pos.get(nid)
    const label = nodes.get(nid)
    const href = nodeHrefAttrs(label, interactive)
    const { bw, bh, lines } = geom.sizes.get(nid)
    const y0 = y - bh / 2 + 10 + 11
    const labels = lines.map((line, i) =>
      `<text x="${x.toFixed(1)}" y="${(y0 + i * 14).toFixed(1)}" text-anchor="middle" fill="${pal.nodeText}" font-size="11" font-family="sans-serif">${esc(line)}</text>`)
    parts.push(
      `<a${href}><rect x="${(x - bw / 2).toFixed(1)}" y="${(y - bh / 2).toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="6" fill="${pal.nodeFill}" stroke="${pal.nodeStroke}"/>`
      + `${labels.join('')}</a>`,
    )
  }
  parts.push('</svg>')
  return parts.join('')
}
