import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { InteractionHandler } from '../src/renderer/InteractionHandler.js'
import {
  ZOOM_PRESET_PERCENTAGES,
  buildZoomPresetOptions,
  matchZoomPresetValue,
  oneToOneTpp,
  wheelZoomFactor,
} from '../src/utils/zoomPresets.js'

describe('zoomPresets', () => {
  it('matches desktop percentage list and Fit last', () => {
    assert.deepEqual([...ZOOM_PRESET_PERCENTAGES], [1, 2, 5, 10, 25, 50, 75])
    const opts = buildZoomPresetOptions(100, 0.5)
    assert.deepEqual(opts.map(o => o.label), ['1%', '2%', '5%', '10%', '25%', '50%', '75%', 'Fit'])
    assert.equal(opts.at(-1).value, 'fit')
  })

  it('drops presets tighter than the 1:1 floor', () => {
    const opts = buildZoomPresetOptions(100, 8)
    assert.deepEqual(opts.map(o => o.label), ['10%', '25%', '50%', '75%', 'Fit'])
  })

  it('selects Fit near full span and matches 50% within 1%', () => {
    const opts = buildZoomPresetOptions(100, 0.5)
    assert.equal(matchZoomPresetValue(1, opts), 'fit')
    assert.equal(matchZoomPresetValue(0.995, opts), 'fit')
    assert.equal(matchZoomPresetValue(0.5, opts), '50')
    assert.equal(matchZoomPresetValue(0.503, opts), '50')
    assert.equal(matchZoomPresetValue(0.37, opts), '')
    assert.equal(
      matchZoomPresetValue(1.43, opts), 'fit',
      'at or past Fit (span >= full trace) selects Fit so Zoom Out stays grayed')
  })

  it('zooms a notch of the wheel by 15 %, and a pinch as far as the fingers move', () => {
    const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ${b}`)
    near(wheelZoomFactor({ deltaY: -120, deltaMode: 0 }), 1.15)
    near(wheelZoomFactor({ deltaY: 100, deltaMode: 0 }), 1 / 1.15)
    near(wheelZoomFactor({ deltaY: -3, deltaMode: 1 }), 1.15)
    near(wheelZoomFactor({ deltaY: 0, deltaMode: 0 }), 1)
    // Ten steps of a pinch to twice the size.
    near(wheelZoomFactor({ deltaY: -10 * Math.log(2), deltaMode: 0 }) ** 10, 2)
  })

  it('zooms the timeline as far as the fingers move', () => {
    const el = { style: {}, addEventListener() {}, removeEventListener() {}, getBoundingClientRect: () => ({ left: 0, top: 0 }) }
    const raf = globalThis.requestAnimationFrame
    globalThis.requestAnimationFrame = (fn) => { fn(); return 0 }
    try {
      for (const orientation of ['h', 'v']) {
        let vp = { timeStart: 0, timeEnd: 1e9, canvasW: 1000, canvasH: 500 }
        const handler = new InteractionHandler(el, {
          getTrace: () => ({ timeMin: 0, timeMax: 1e9 }),
          getViewport: () => vp,
          getOptions: () => ({ orientation, vertHeaderH: 0 }),
          onViewportChange: (v) => { vp = v },
        })
        const wheel = deltaY => handler._onWheel({
          preventDefault() {}, ctrlKey: true, deltaY, deltaMode: 0, clientX: 500, clientY: 250,
        })
        for (let i = 0; i < 20; i++) wheel(-5 * Math.log(1.2))
        assert.ok(Math.abs(1e9 / (vp.timeEnd - vp.timeStart) - 1.2) < 1e-6)
        wheel(0)
        assert.ok(Math.abs(1e9 / (vp.timeEnd - vp.timeStart) - 1.2) < 1e-6)
        wheel(-120)
        assert.ok(Math.abs(1e9 / (vp.timeEnd - vp.timeStart) - 1.2 * 1.15) < 1e-6)
      }
    } finally {
      globalThis.requestAnimationFrame = raf
    }
    const src = readFileSync(new URL('../src/components/CpuLoadPanel.vue', import.meta.url), 'utf8')
    assert.match(src, /const factor = 1 \/ wheelZoomFactor\(e\)/)
  })

  it('takes the 1:1 zoom level in ns/px in every trace, as the desktop', () => {
    assert.equal(oneToOneTpp(2, 'ns'), 2)
    assert.equal(oneToOneTpp(2, 'us'), 0.002)
    assert.equal(oneToOneTpp(2, 'ms'), 0.000002)
    assert.equal(oneToOneTpp(2), 2)
    const src = (f) => readFileSync(new URL(`../src/components/${f}.vue`, import.meta.url), 'utf8')
    // No use of the setting without the conversion.
    assert.equal(
      src('TimelinePanel').match(/timescalePerPxDefault/g).length,
      src('TimelinePanel').match(/oneToOneTpp\(layout\(\)\.timescalePerPxDefault, props\.trace\.timeScale\)/g).length)
    assert.match(src('Toolbar'), /formatTimescalePerPx\(tspx, 'ns'\)/)
    // The tooltip follows the setting: getTimelineLayout() is not reactive.
    assert.match(src('Toolbar'), /const tspx = props\.timescalePerPxDefault/)
    assert.match(src('SettingsDialog'), />ns\/px</)
  })
})
