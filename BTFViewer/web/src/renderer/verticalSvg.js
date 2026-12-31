/**
 * verticalSvg.js – the vertical timeline as a vector SVG.
 *
 * The canvas drawing code runs on SvgContext, which writes down as SVG what it
 * is told to draw. So the file shows what the screen shows.
 */
import {
  HEADER_H, RULER_W,
  buildColumnLayout, renderVertical, drawCursorsVertical, drawMarksVertical,
} from './TimelineRenderer.js'
import { drawColumnHeader } from './labelColumnCapture.js'
import { MEASUREMENT_FONT, drawMeasurements, layoutMeasurements } from './measurements.js'
import { esc } from './SvgExporter.js'
import { tagAlias } from '../utils/tagAnalysis.js'

const ANCHORS = { left: 'start', center: 'middle', right: 'end' }
const BASELINES = { top: 'hanging', middle: 'middle', bottom: 'text-after-edge' }
const INITIAL_STATE = {
  fillStyle: '#000000',
  strokeStyle: '#000000',
  lineWidth: 1,
  lineJoin: 'miter',
  globalAlpha: 1,
  font: '10px sans-serif',
  textAlign: 'left',
  textBaseline: 'alphabetic',
  _dash: '',
  _transform: '',
  _groups: 0, // <g clip-path> opened since the last save()
}

const num = v => String(Math.round(v * 100) / 100)

function parseFont(font) {
  const [, bold, size, family] = /^(bold )?(\d+)px (.+)$/.exec(font) || [null, '', '10', 'sans-serif']
  return { bold: !!bold, size: Number(size), family }
}

/** The part of CanvasRenderingContext2D that the timeline uses. */
class SvgContext {
  constructor(measure) {
    Object.assign(this, INITIAL_STATE)
    this.els = []
    this.defs = []
    this._stack = []
    this._path = ''
    this._measure = measure
      // A monospace letter is about 0.6 of its height wide.
      || ((text, font) => text.length * parseFont(font).size * 0.6)
  }

  save() {
    this._stack.push(Object.fromEntries(Object.keys(INITIAL_STATE).map(k => [k, this[k]])))
    this._groups = 0
  }

  restore() {
    const state = this._stack.pop()
    if (!state) return
    for (let i = 0; i < this._groups; i++) this.els.push('</g>')
    Object.assign(this, state)
  }

  _put(tag, attrs, alpha = this.globalAlpha, text = null) {
    const opacity = alpha < 1 ? ` opacity="${num(alpha)}"` : ''
    const transform = this._transform ? ` transform="${this._transform.trim()}"` : ''
    this.els.push(`<${tag} ${attrs}${opacity}${transform}${text === null ? '/>' : `>${esc(text)}</${tag}>`}`)
  }

  _strokeAttrs() {
    return `fill="none" stroke="${this.strokeStyle}" stroke-width="${num(this.lineWidth)}"`
      + (this.lineJoin === 'miter' ? '' : ` stroke-linejoin="${this.lineJoin}"`)
      + (this._dash ? ` stroke-dasharray="${this._dash}"` : '')
  }

  /** Filled rectangle; also the segment batcher of the renderer (see `gpuBatch`). */
  addRect(x, y, w, h, color, alpha = 1) {
    if (!(w > 0 && h > 0)) return
    this._put('rect', `x="${num(x)}" y="${num(y)}" width="${num(w)}" height="${num(h)}" fill="${color}"`, alpha)
  }

  clearRect() {}
  fillRect(x, y, w, h) { this.addRect(x, y, w, h, this.fillStyle, this.globalAlpha) }

  strokeRect(x, y, w, h) {
    if (!(w > 0 && h > 0)) return
    this._put('rect', `x="${num(x)}" y="${num(y)}" width="${num(w)}" height="${num(h)}" ${this._strokeAttrs()}`)
  }

  beginPath() { this._path = '' }
  closePath() { this._path += 'Z' }
  moveTo(x, y) { this._path += `M${num(x)} ${num(y)}` }
  lineTo(x, y) { this._path += `${this._path ? 'L' : 'M'}${num(x)} ${num(y)}` }
  rect(x, y, w, h) { this._path += `M${num(x)} ${num(y)}h${num(w)}v${num(h)}h${num(-w)}Z` }

  /** Whole circles only: nothing else is drawn on the timeline. */
  arc(x, y, r) {
    const half = `${num(r)} ${num(r)} 0 1 1`
    this._path += `M${num(x + r)} ${num(y)}A${half} ${num(x - r)} ${num(y)}A${half} ${num(x + r)} ${num(y)}Z`
  }

  fill() { if (this._path) this._put('path', `d="${this._path}" fill="${this.fillStyle}"`) }
  stroke() { if (this._path) this._put('path', `d="${this._path}" ${this._strokeAttrs()}`) }

  clip() {
    const id = `clip-${this.defs.length}`
    this.defs.push(`<clipPath id="${id}"><path d="${this._path}"/></clipPath>`)
    this.els.push(`<g clip-path="url(#${id})">`)
    this._groups += 1
  }

  setLineDash(dash) { this._dash = dash.join(',') }
  translate(x, y) { this._transform += ` translate(${num(x)} ${num(y)})` }
  rotate(angle) { this._transform += ` rotate(${num(angle * 180 / Math.PI)})` }
  measureText(text) { return { width: this._measure(text, this.font) } }

  fillText(text, x, y) {
    const { bold, size, family } = parseFont(this.font)
    const baseline = BASELINES[this.textBaseline]
    this._put('text', `x="${num(x)}" y="${num(y)}" fill="${this.fillStyle}" `
      + `font-family="${family}" font-size="${size}"${bold ? ' font-weight="bold"' : ''} `
      + `text-anchor="${ANCHORS[this.textAlign] || 'start'}"`
      + `${baseline ? ` dominant-baseline="${baseline}"` : ''} xml:space="preserve"`,
    this.globalAlpha, String(text))
  }
}

/**
 * Render the vertical timeline as an SVG string: column names on top, below
 * them the columns with the time running down.
 *
 * @param {object} trace     BtfTrace from parseBtf()
 * @param {object} viewport  { timeStart, timeEnd, scrollX, canvasW, canvasH }, the height without the names
 * @param {object} options   as for renderVertical(), and { headerH, cursors, marks, measurements,
 *                           timeDecimals, measureText(text, font) }
 * @returns {string}         SVG markup ready for download
 */
export function renderVerticalToSvg(trace, viewport, options = {}) {
  const { timeStart, timeEnd, scrollX = 0, canvasW, canvasH: bodyH } = viewport
  const {
    headerH = HEADER_H, cursors = [], marks = [], measurements = [], timeDecimals = 3,
    darkMode = true, tagRepresentations = {},
  } = options
  if (!(timeEnd > timeStart) || canvasW <= 0 || bodyH <= 0) return ''

  const canvasH = headerH + bodyH
  const pxPerNs = bodyH / (timeEnd - timeStart)
  const columnLayout = options.columnLayout ?? buildColumnLayout(
    trace, options.viewMode || 'task', options.expanded || new Set(), 0,
    options.showSti !== false, options.stiExpanded || new Set())

  const ctx = new SvgContext(options.measureText)
  ctx.save()
  ctx.fillStyle = darkMode ? '#1E1E1E' : '#FFFFFF'
  ctx.fillRect(0, 0, canvasW, canvasH)
  renderVertical(ctx, trace, { timeStart, timeEnd, scrollX, canvasW, canvasH }, {
    ...options, darkMode, columnLayout, labelHeaderH: headerH, skipColumnHeaders: true, gpuBatch: ctx,
  })

  ctx.font = MEASUREMENT_FONT
  const shapes = layoutMeasurements(measurements, {
    vertical: true,
    rows: columnLayout.cols,
    rowOffset: -scrollX,
    trace,
    timeStart,
    pxPerNs,
    timeOffset: headerH,
    viewLo: headerH,
    viewHi: canvasH,
    orthLo: RULER_W,
    decimals: timeDecimals,
    textWidth: text => ctx.measureText(text).width,
  })
  drawMeasurements(ctx, shapes, { vertical: true, clip: [RULER_W, headerH, canvasW - RULER_W, bodyH] })
  drawMarksVertical(ctx, marks, trace, timeStart, pxPerNs, canvasW, canvasH, headerH, darkMode, null, timeDecimals)
  drawCursorsVertical(ctx, cursors, trace, timeStart, pxPerNs, canvasW, canvasH, headerH, darkMode, timeDecimals)
  ctx.restore()

  drawColumnHeader(ctx, {
    columnLayout: {
      cols: columnLayout.cols.map(col => (col.type === 'sti'
        ? { ...col, label: tagAlias(col.key, tagRepresentations) || col.label }
        : col)),
    },
    scrollX,
    canvasW,
    headerH,
    darkMode,
    expanded: options.expanded,
  })

  return (
    '<svg xmlns="http://www.w3.org/2000/svg" ' +
    `width="${canvasW}" height="${canvasH}" viewBox="0 0 ${canvasW} ${canvasH}">\n` +
    (ctx.defs.length ? `<defs>\n${ctx.defs.join('\n')}\n</defs>\n` : '') +
    ctx.els.join('\n') +
    '\n</svg>'
  )
}
