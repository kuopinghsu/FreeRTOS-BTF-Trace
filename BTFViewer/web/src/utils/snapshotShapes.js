/**
 * The annotations of the Snapshot Editor: what they are, how they are grabbed
 * and changed, and how they are drawn. Everything is in pixels of the picture.
 *
 * Mirrors SnapshotEditorDialog (btf_viewer_pkg/stats.py).
 */

export const LINE_KINDS = new Set(['line', 'arrow', 'dblarrow', 'dash', 'highlight'])
export const BOX_KINDS = new Set(['rect', 'circle', 'blur'])
export const STROKE_KINDS = new Set(['rect', 'circle', 'line', 'arrow', 'dblarrow', 'dash', 'highlight'])
/** These can be dashed, and can have a label. */
export const DASHABLE_KINDS = new Set(['rect', 'circle', 'line', 'arrow', 'dblarrow', 'dash'])
/** These are drawn without a white line around them. */
const NO_OUTLINE = new Set(['highlight', 'badge', 'blur', 'crop'])

export const BADGE_RADIUS = 15
const FONT = 'sans-serif'

export function cloneShape(shape) {
  return { ...shape }
}

export function moveShape(s, dx, dy) {
  if (LINE_KINDS.has(s.type)) {
    s.x1 += dx; s.y1 += dy
    s.x2 += dx; s.y2 += dy
  } else {
    s.x += dx; s.y += dy
  }
}

export function nextBadgeNumber(shapes) {
  return 1 + shapes.reduce((m, s) => (s.type === 'badge' ? Math.max(m, s.n) : m), 0)
}

// ── Texts ─────────────────────────────────────────────────────────────────────

let _measure = null

/** How wide a text is, or about how wide where nothing can be drawn. */
export function textWidth(text, fontSize) {
  if (_measure === null) {
    _measure = typeof document === 'undefined'
      ? false
      : document.createElement('canvas').getContext('2d') || false
  }
  if (!_measure) return text.length * fontSize * 0.6
  _measure.font = `bold ${fontSize}px ${FONT}`
  return _measure.measureText(text).width
}

/** The width of the line around letters of this size, half of it outside. */
export function haloWidth(fontSize) {
  return Math.max(3, 0.22 * fontSize)
}

export function labelAngle(s) {
  if (!LINE_KINDS.has(s.type)) return 0
  const angle = Math.atan2(s.y2 - s.y1, s.x2 - s.x1)
  if (angle > Math.PI / 2) return angle - Math.PI
  if (angle < -Math.PI / 2) return angle + Math.PI
  return angle
}

/** The middle of the label of a shape. */
export function labelCenter(s) {
  return LINE_KINDS.has(s.type)
    ? { x: (s.x1 + s.x2) / 2, y: (s.y1 + s.y2) / 2 }
    : { x: s.x + s.w / 2, y: s.y + s.h / 2 }
}

// ── Geometry ──────────────────────────────────────────────────────────────────

export function shapeBounds(s) {
  if (s.type === 'badge') {
    const r = s.r || BADGE_RADIUS
    return { x: s.x - r, y: s.y - r, w: 2 * r, h: 2 * r }
  }
  if (s.type === 'text') {
    return { x: s.x, y: s.y, w: textWidth(s.text, s.fontSize), h: s.fontSize * 1.1 }
  }
  if (LINE_KINDS.has(s.type)) {
    return {
      x: Math.min(s.x1, s.x2),
      y: Math.min(s.y1, s.y2),
      w: Math.abs(s.x2 - s.x1),
      h: Math.abs(s.y2 - s.y1),
    }
  }
  return { x: s.x, y: s.y, w: s.w, h: s.h }
}

function distanceToSegment(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1
  const dy = y2 - y1
  const lenSq = dx * dx + dy * dy
  if (lenSq < 1e-6) return Math.hypot(px - x1, py - y1)
  const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / lenSq))
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy))
}

function inBox(b, x, y, near) {
  return x >= b.x - near && x <= b.x + b.w + near && y >= b.y - near && y <= b.y + b.h + near
}

/** The topmost shape at this point, or near it on the screen; else -1. */
export function hitTest(shapes, x, y, scale) {
  const near = 10 / scale
  for (let i = shapes.length - 1; i >= 0; i--) {
    const s = shapes[i]
    if (s.type === 'badge') {
      if (Math.hypot(x - s.x, y - s.y) <= (s.r || BADGE_RADIUS) + near) return i
    } else if (LINE_KINDS.has(s.type)) {
      // As thick as it is drawn: a highlighter is far wider than its width.
      const w = Number(s.width) || 2
      const half = s.type === 'highlight' ? Math.max(w * 3, 10) / 2 : w
      if (distanceToSegment(x, y, s.x1, s.y1, s.x2, s.y2) < near + half) return i
    } else if (inBox(shapeBounds(s), x, y, near)) {
      return i
    }
  }
  return -1
}

/**
 * The number, or the text, at this point, for the tool that makes such: also
 * under another shape, and not as far around it as hitTest(), so that the next
 * one can be placed close by.
 */
export function ownHit(shapes, tool, x, y, scale) {
  if (tool !== 'badge' && tool !== 'text') return -1
  const near = 3 / scale
  for (let i = shapes.length - 1; i >= 0; i--) {
    const s = shapes[i]
    if (s.type !== tool) continue
    if (tool === 'badge') {
      if (Math.hypot(x - s.x, y - s.y) <= (s.r || BADGE_RADIUS) + near) return i
    } else if (inBox(shapeBounds(s), x, y, near)) {
      return i
    }
  }
  return -1
}

/** The handles of a shape; those of a box by the side or corner they are at. */
export function controlPoints(s) {
  if (LINE_KINDS.has(s.type)) {
    return [{ id: 'start', x: s.x1, y: s.y1 }, { id: 'end', x: s.x2, y: s.y2 }]
  }
  if (!BOX_KINDS.has(s.type)) return []
  const [l, m, r] = [s.x, s.x + s.w / 2, s.x + s.w]
  const [t, c, b] = [s.y, s.y + s.h / 2, s.y + s.h]
  return [
    { id: 'nw', x: l, y: t }, { id: 'n', x: m, y: t }, { id: 'ne', x: r, y: t },
    { id: 'e', x: r, y: c }, { id: 'se', x: r, y: b }, { id: 's', x: m, y: b },
    { id: 'sw', x: l, y: b }, { id: 'w', x: l, y: c },
  ]
}

export function hitControlPoint(s, x, y, scale) {
  if (!s) return ''
  const near = 10 / scale
  return controlPoints(s).find(p => Math.hypot(x - p.x, y - p.y) <= near)?.id || ''
}

export function cursorForHandle(id) {
  if (id === 'nw' || id === 'se') return 'nwse-resize'
  if (id === 'ne' || id === 'sw') return 'nesw-resize'
  if (id === 'n' || id === 's') return 'ns-resize'
  if (id === 'e' || id === 'w') return 'ew-resize'
  return 'crosshair'
}

const SNAP_NEAR = 2 * Math.PI / 180

/** The end of a line, taken to a multiple of 45° when it is near one or *force*. */
export function snapLineEnd(x1, y1, x2, y2, force = false) {
  const dist = Math.hypot(x2 - x1, y2 - y1)
  if (dist < 2) return { x: x2, y: y2 }
  const angle = Math.atan2(y2 - y1, x2 - x1)
  const snapped = Math.round(angle / (Math.PI / 4)) * (Math.PI / 4)
  if (!force && Math.abs(angle - snapped) >= SNAP_NEAR) return { x: x2, y: y2 }
  return { x: x1 + dist * Math.cos(snapped), y: y1 + dist * Math.sin(snapped) }
}

/** The box between two corners; with *square* it is one, from *from* on. */
function boxBetween(from, to, square = false) {
  let w = Math.abs(to.x - from.x)
  let h = Math.abs(to.y - from.y)
  if (square) w = h = Math.min(w, h)
  return {
    x: to.x < from.x ? from.x - w : from.x,
    y: to.y < from.y ? from.y - h : from.y,
    w,
    h,
  }
}

/** The corner that stays where it is while the opposite one is dragged. */
export function handleAnchor(s, id) {
  if (!BOX_KINDS.has(s.type) || id.length !== 2) return null
  return {
    x: id.includes('w') ? s.x + s.w : s.x,
    y: id.includes('n') ? s.y + s.h : s.y,
  }
}

export function dragHandle(s, id, pos, anchor, force = false) {
  if (id === 'start') {
    const end = snapLineEnd(s.x2, s.y2, pos.x, pos.y, force)
    s.x1 = end.x; s.y1 = end.y
  } else if (id === 'end') {
    const end = snapLineEnd(s.x1, s.y1, pos.x, pos.y, force)
    s.x2 = end.x; s.y2 = end.y
  } else if (anchor) {
    Object.assign(s, boxBetween(anchor, pos, force))
  }
}

/** The far side of a box while one of its sides is dragged. */
export function sideAnchor(s, id) {
  return id === 'n' ? s.y + s.h : id === 's' ? s.y : id === 'w' ? s.x + s.w : s.x
}

export function dragSide(s, id, pos, far) {
  if (id === 'n' || id === 's') {
    s.y = Math.min(pos.y, far)
    s.h = Math.abs(pos.y - far)
  } else {
    s.x = Math.min(pos.x, far)
    s.w = Math.abs(pos.x - far)
  }
}

/** The shape that a drag with a tool makes. */
export function buildShape(type, from, to, style, force = false) {
  if (type === 'crop') return { type, ...boxBetween(from, to, force) }
  const base = { type, color: style.color, width: style.width }
  if (type === 'blur') return { ...base, ...boxBetween(from, to, force), strength: 4 }
  if (DASHABLE_KINDS.has(type) && style.dashed) base.dashed = true
  if (BOX_KINDS.has(type)) return { ...base, ...boxBetween(from, to, force) }
  const end = snapLineEnd(from.x, from.y, to.x, to.y, force)
  return { ...base, x1: from.x, y1: from.y, x2: end.x, y2: end.y }
}

/** Too small to have been meant. */
export function isTrivial(s) {
  return LINE_KINDS.has(s.type)
    ? Math.hypot(s.x2 - s.x1, s.y2 - s.y1) < 3
    : s.w < 3 && s.h < 3
}

/** The size of a shape in the head of the settings. */
export function shapeSizeText(s) {
  if (s.type === 'text') return `${s.fontSize} pt`
  if (s.type === 'badge') return `#${s.n}`
  if (LINE_KINDS.has(s.type)) return `${Math.round(Math.hypot(s.x2 - s.x1, s.y2 - s.y1))} px`
  return `${Math.round(s.w)} × ${Math.round(s.h)}`
}

export function pixelSizeText(w, h) {
  const n = v => Math.round(v).toLocaleString('en-US')
  return `${n(w)} × ${n(h)} px`
}

// ── Drawing ───────────────────────────────────────────────────────────────────

export function isDashed(s) {
  return !!s.dashed || s.type === 'dash'
}

/**
 * The dashes of a shape and the gaps between them, if it has any. The ends of a
 * dash reach into the gap, by the width of the line in all: the gap grows with it.
 */
export function dashPattern(s) {
  return isDashed(s) ? [16 + 0.8 * s.width, 8 + 1.6 * s.width] : []
}

function strokeSegment(ctx, x1, y1, x2, y2) {
  ctx.beginPath()
  ctx.moveTo(x1, y1)
  ctx.lineTo(x2, y2)
  ctx.stroke()
}

/** A line, with room for the label in its middle. */
function strokeLine(ctx, x1, y1, x2, y2, label, fontSize) {
  const len = Math.hypot(x2 - x1, y2 - y1)
  const gap = label ? Math.max(textWidth(label, fontSize), fontSize) / 2 + 6 : 0
  if (!gap || gap * 2.2 >= len) {
    strokeSegment(ctx, x1, y1, x2, y2)
    return
  }
  const [mx, my] = [(x1 + x2) / 2, (y1 + y2) / 2]
  const [ux, uy] = [(x2 - x1) / len * gap, (y2 - y1) / len * gap]
  strokeSegment(ctx, x1, y1, mx - ux, my - uy)
  strokeSegment(ctx, mx + ux, my + uy, x2, y2)
}

function arrowHead(ctx, x, y, angle, len, around) {
  const half = Math.PI / 7
  ctx.setLineDash([])
  ctx.beginPath()
  ctx.moveTo(x, y)
  ctx.lineTo(x - len * Math.cos(angle - half), y - len * Math.sin(angle - half))
  ctx.lineTo(x - len * Math.cos(angle + half), y - len * Math.sin(angle + half))
  ctx.closePath()
  ctx.fill()
  if (around) ctx.stroke()
}

function paintArrow(ctx, s, label, labelSize, around) {
  const dist = Math.hypot(s.x2 - s.x1, s.y2 - s.y1)
  if (dist < 2) return
  const angle = Math.atan2(s.y2 - s.y1, s.x2 - s.x1)
  const len = Math.max(s.width * 5, 14)
  // The line ends within the heads.
  const [ix, iy] = [len * 0.6 * Math.cos(angle), len * 0.6 * Math.sin(angle)]
  const both = s.type === 'dblarrow'
  strokeLine(ctx, both ? s.x1 + ix : s.x1, both ? s.y1 + iy : s.y1, s.x2 - ix, s.y2 - iy, label, labelSize)
  arrowHead(ctx, s.x2, s.y2, angle, len, around)
  if (both) arrowHead(ctx, s.x1, s.y1, angle + Math.PI, len, around)
}

function paintLetters(ctx, text, x, y, fontSize, around) {
  ctx.font = `bold ${fontSize}px ${FONT}`
  ctx.setLineDash([])
  if (around) {
    ctx.lineWidth = haloWidth(fontSize)
    ctx.lineJoin = 'round'
    ctx.strokeText(text, x, y)
  } else {
    ctx.fillText(text, x, y)
  }
}

function paintBadge(ctx, s) {
  const r = s.r || BADGE_RADIUS
  ctx.beginPath()
  ctx.arc(s.x, s.y, r, 0, 2 * Math.PI)
  ctx.fill()
  ctx.lineWidth = Math.max(2, r * 0.16)
  ctx.strokeStyle = '#ffffff'
  ctx.stroke()
  ctx.fillStyle = '#ffffff'
  ctx.font = `bold ${Math.round(r * 1.15)}px ${FONT}`
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  ctx.fillText(String(s.n), s.x, s.y + r * 0.04)
}

let _tile = null

/** Large squares in place of what the picture shows there. */
function paintBlur(ctx, s, image) {
  if (!image) return
  const [x, y] = [Math.round(s.x), Math.round(s.y)]
  const [w, h] = [Math.max(1, Math.round(s.w)), Math.max(1, Math.round(s.h))]
  const strength = Math.min(10, Math.max(1, s.strength || 4))
  const block = Math.max(3, Math.round(Math.min(w, h) / (15 - strength)))
  const [sx, sy] = [Math.max(0, x), Math.max(0, y)]
  const [sw, sh] = [
    Math.min(image.naturalWidth, x + w) - sx,
    Math.min(image.naturalHeight, y + h) - sy,
  ]
  if (sw <= 0 || sh <= 0) return
  _tile ||= document.createElement('canvas')
  _tile.width = Math.max(1, Math.round(sw / block))
  _tile.height = Math.max(1, Math.round(sh / block))
  const small = _tile.getContext('2d')
  small.imageSmoothingEnabled = false
  small.drawImage(image, sx, sy, sw, sh, 0, 0, _tile.width, _tile.height)
  ctx.imageSmoothingEnabled = false
  ctx.drawImage(_tile, 0, 0, _tile.width, _tile.height, sx, sy, sw, sh)
}

/** One shape, or with *around* the white line around it. */
function paintShape(ctx, s, env, around) {
  if (around && NO_OUTLINE.has(s.type)) return
  const editing = env.editing?.shape === s
  if (s.type === 'text' && editing) return
  // While the label is typed the line leaves room for what is there so far.
  const label = editing ? env.editing.text.trim() : s.label
  const labelSize = s.labelFontSize ?? env.fontSize ?? 20

  ctx.save()
  ctx.globalAlpha = (s.opacity ?? 1) * (s.type === 'highlight' ? 0.3 : 1)
  ctx.strokeStyle = ctx.fillStyle = around ? '#ffffff' : s.color
  ctx.lineWidth = s.width + (around ? 2 : 0)
  ctx.lineCap = s.type === 'rect' ? 'square' : 'round'
  ctx.lineJoin = s.type === 'rect' ? 'miter' : 'round'
  ctx.setLineDash(dashPattern(s))

  switch (s.type) {
    case 'line':
    case 'dash':
      strokeLine(ctx, s.x1, s.y1, s.x2, s.y2, label, labelSize)
      break
    case 'arrow':
    case 'dblarrow':
      paintArrow(ctx, s, label, labelSize, around)
      break
    case 'highlight':
      ctx.lineWidth = Math.max(s.width * 3, 10)
      strokeSegment(ctx, s.x1, s.y1, s.x2, s.y2)
      break
    case 'rect':
      ctx.strokeRect(s.x, s.y, s.w, s.h)
      break
    case 'circle':
      ctx.beginPath()
      ctx.ellipse(s.x + s.w / 2, s.y + s.h / 2, s.w / 2, s.h / 2, 0, 0, 2 * Math.PI)
      ctx.stroke()
      break
    case 'text':
      ctx.textBaseline = 'top'
      paintLetters(ctx, s.text, s.x, s.y, s.fontSize, around)
      break
    case 'badge':
      paintBadge(ctx, s)
      break
    case 'blur':
      paintBlur(ctx, s, env.image)
      break
  }

  if (s.label && !editing && s.type !== 'text') {
    const at = labelCenter(s)
    ctx.translate(at.x, at.y)
    ctx.rotate(labelAngle(s))
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    paintLetters(ctx, s.label, 0, 0, labelSize, around)
  }
  ctx.restore()
}

/**
 * All shapes, the white lines first so that they never cover a colour.
 *
 * @param {object} env  image: the picture (for blur), fontSize: of labels that
 *   have none, editing: { shape, text } while a text or a label is typed
 */
export function paintShapes(ctx, shapes, env = {}) {
  for (const s of shapes) paintShape(ctx, s, env, true)
  for (const s of shapes) paintShape(ctx, s, env, false)
}

function dashedFrame(ctx, x, y, w, h, scale, color) {
  ctx.setLineDash([5 / scale, 4 / scale])
  ctx.lineWidth = 1.5 / scale
  ctx.strokeStyle = color
  ctx.strokeRect(x, y, w, h)
}

/** The frame of the part that is kept, and dark what is around it. */
export function paintCrop(ctx, c, width, height, scale) {
  ctx.save()
  if (width) {
    ctx.fillStyle = 'rgba(0, 0, 0, 0.5)'
    ctx.beginPath()
    ctx.rect(0, 0, width, height)
    ctx.rect(c.x, c.y, c.w, c.h)
    ctx.fill('evenodd')
  }
  dashedFrame(ctx, c.x, c.y, c.w, c.h, scale, 'rgba(255, 255, 255, 0.92)')
  ctx.restore()
}

/** The frame and the handles of the selected shape. */
export function paintSelection(ctx, s, scale) {
  ctx.save()
  // The frame would hide the lines of these; their handles say enough.
  if (!LINE_KINDS.has(s.type) && s.type !== 'rect') {
    const b = shapeBounds(s)
    const pad = s.type === 'text' || s.type === 'badge' ? 5 / scale : 0
    dashedFrame(ctx, b.x - pad, b.y - pad, b.w + 2 * pad, b.h + 2 * pad, scale, '#50beff')
  }
  ctx.setLineDash([])
  ctx.fillStyle = '#ffffff'
  ctx.strokeStyle = '#2c8cff'
  ctx.lineWidth = 1.8 / scale
  for (const p of controlPoints(s)) {
    ctx.beginPath()
    ctx.arc(p.x, p.y, 6 / scale, 0, 2 * Math.PI)
    ctx.fill()
    ctx.stroke()
  }
  ctx.restore()
}
