import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { parseBtf } from '../src/parser/btfParser.js'
import { drawColumnHeader, drawLabelColumn } from '../src/renderer/labelColumnCapture.js'
import { renderToSvg } from '../src/renderer/SvgExporter.js'
import { RULER_H, buildColumnLayout, buildRowLayout, render } from '../src/renderer/TimelineRenderer.js'
import { getTimelineLayout } from '../src/utils/timelineLayout.js'
import { createMockCanvas } from './mockCanvas.js'

if (typeof globalThis.Path2D === 'undefined') {
  globalThis.Path2D = class { rect() {} }
}

const trace = await parseBtf(`#timeScale ns
0,Core_0,0,T,[0/1]Alpha,0,resume
0,Core_1,0,T,[1/2]Beta,0,resume
400,Core_0,0,T,[0/1]Alpha,0,preempt
400,Core_0,0,T,[0/3]Gamma,0,resume
500,Core_0,0,STI,chanA,0,trigger,
500,Core_0,0,STI,tag0_event,0,trigger,10
1000,Core_0,0,T,[0/3]Gamma,0,preempt
1000,Core_1,0,T,[1/2]Beta,0,preempt
`)
const VIEW = { timeStart: 0, timeEnd: 1000, scrollY: 0, canvasW: 1000, canvasH: 400 }

/** The texts in the column on the left, without the one in the corner. */
const labels = svg => [...svg.matchAll(/<text x="4" [^>]*>([^<]*)</g)].map(m => m[1])
  .filter(t => !t.includes(' / '))

describe('SVG of the horizontal timeline', () => {
  it('has the filtered rows that are on screen', () => {
    const beta = trace.tasks.find(mk => mk.includes('Beta'))
    const all = labels(renderToSvg(trace, VIEW, { showSti: false }))
    assert.equal(all.length, 3)
    for (const filter of [{ taskFilterKeys: [beta] }, { taskFilterText: 'beta' }]) {
      const names = labels(renderToSvg(trace, VIEW, { showSti: false, ...filter }))
      assert.deepEqual(names, all.filter(t => t.includes('Beta')))
    }
    const expanded = new Set(trace.coreNames)
    const cores = labels(renderToSvg(trace, VIEW,
      { viewMode: 'core', expanded, showSti: false, coreFilterKeys: ['Core_1'] }))
    assert.ok(cores.some(t => t.includes('Beta')))
    assert.ok(!cores.some(t => /Alpha|Gamma|Core_0/.test(t)), cores.join())
  })

  it('takes the row layout of the canvas', () => {
    const rowLayout = buildRowLayout(trace, 'task', new Set(), 0, false, new Set(), false, null, 'gamma')
    const before = rowLayout.rows.map(r => r.y)
    assert.match(labels(renderToSvg(trace, VIEW, { rowLayout })).join(), /^[^,]*Gamma[^,]*$/)
    assert.deepEqual(rowLayout.rows.map(r => r.y), before)
    const src = readFileSync(new URL('../src/components/TimelinePanel.vue', import.meta.url), 'utf8')
    const call = /renderToSvg\(props\.trace[\s\S]*?\n {2}\}\)/.exec(src)[0]
    for (const name of ['rowLayout', 'migratedOnlyFilter', 'taskFilterKeys', 'taskFilterText']) {
      assert.ok(call.includes(`${name}:`), name)
    }
  })

  it('leaves the bar of a core empty while a task filter is on', () => {
    const opts = { viewMode: 'core', showSti: false }
    const bars = svg => svg.match(/<rect [^>]*rx="1"\/>/g)?.length ?? 0
    assert.ok(bars(renderToSvg(trace, VIEW, opts)) >= 3)
    assert.equal(bars(renderToSvg(trace, VIEW, { ...opts, taskFilterText: 'beta' })), 0)
  })

  it('cuts a long bar to the view', () => {
    const { labelW } = getTimelineLayout()
    const svg = renderToSvg(trace, { ...VIEW, timeStart: 399.999, timeEnd: 400.001 }, { showSti: false })
    const bars = [...svg.matchAll(/<rect x="([^"]*)" [^>]*width="([^"]*)" [^>]*fill="[^"]*" rx="1"\/>/g)]
      .map(m => [Number(m[1]) - labelW, Number(m[2])])
    assert.deepEqual(bars.sort((a, b) => a[0] - b[0] || a[1] - b[1]), [[-50, 550], [-50, 1100], [500, 550]])
  })

  it('keeps scrolled rows off the ruler', () => {
    const { rowH } = getTimelineLayout()
    const { rows } = buildRowLayout(trace, 'task', new Set(), 0, false)
    // The first row is out of view, the second one half.
    const scrollY = rows[1].y + rowH / 2
    const svg = renderToSvg(trace, { ...VIEW, scrollY }, { showSti: false })
    assert.equal(labels(svg).length, 2)
    const lines = svg.split('\n').filter(l => /^<(rect|text) /.test(l))
    const above = lines.map((l, i) => (Number(/ y="(-?[\d.]+)"/.exec(l)?.[1]) < RULER_H ? i : -1))
    const last = re => lines.findLastIndex((l, i) => above[i] === i && re.test(l))
    // The ruler covers the rows, and the corner covers their labels.
    const cover = [...lines.keys()].filter(i => lines[i].startsWith('<rect x="0" y="0"') && lines[i].includes(`height="${RULER_H}"`))
    assert.equal(cover.length, 2)
    const { labelW } = getTimelineLayout()
    assert.ok(last(new RegExp(`^<rect x="${labelW}" `)) >= 0)
    assert.ok(last(new RegExp(`^<rect x="${labelW}[ ".]`)) < cover[0])
    assert.ok(last(new RegExp(`^<rect x="0" y="[^"]*" width="${labelW}" height="${rowH}"`)) < cover[1])
  })

  it('gives an event without a note the colour it has on screen', () => {
    const { ctx } = createMockCanvas()
    const colors = []
    ctx.fill = () => colors.push(ctx.fillStyle)
    const opts = { showSti: true, showGrid: false, taskFilterText: 'chanA' }
    render(ctx, trace, VIEW, opts)
    const fill = /<polygon points="[^"]*" fill="([^"]*)"/.exec(renderToSvg(trace, VIEW, opts))[1]
    assert.ok(colors.includes(fill), `${fill} not in ${colors.join()}`)
  })
})

describe('names of tag channels in a snapshot', () => {
  const tagRepresentations = { tag0_event: { alias: 'Speed' } }

  it('are those the user gave them', () => {
    const across = createMockCanvas()
    Object.assign(across.ctx, { arc() {}, strokeRect() {} })
    drawLabelColumn(across.ctx, {
      rowLayout: buildRowLayout(trace, 'task', new Set(), 0), width: 200, height: 400, tagRepresentations,
    })
    const down = createMockCanvas()
    Object.assign(down.ctx, { translate() {}, rotate() {} })
    drawColumnHeader(down.ctx, {
      columnLayout: buildColumnLayout(trace, 'task', new Set(), 0), canvasW: 1000, headerH: 200, tagRepresentations,
    })
    for (const { log } of [across, down]) {
      const texts = log.fillTexts.map(t => t.text)
      assert.ok(texts.includes('Speed'), texts.join())
      assert.ok(texts.includes('chanA'), texts.join())
      assert.ok(!texts.includes('tag0_event'))
    }
    const src = readFileSync(new URL('../src/components/TimelinePanel.vue', import.meta.url), 'utf8')
    for (const fn of ['captureLabelColumnBlob', 'captureColumnHeaderBlob']) {
      assert.match(src, new RegExp(`await ${fn}\\(\\{[^)]*tagRepresentations:`))
    }
  })
})
