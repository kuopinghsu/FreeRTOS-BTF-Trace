import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  LB_GAUGE,
  LB_SIGMA_SCALE,
  classifyLoadBalance,
  classifySigma,
  loadBalanceGaugeHtml,
  loadBalanceGaugeSvg,
  needleTipPoint,
  scoreArcPath,
  scoreToNeedleDeg,
  semicirclePath,
  valueToNeedleDeg,
} from '../src/utils/loadBalanceGauge.js'

describe('loadBalanceGauge', () => {
  it('maps score 0/50/100 across a 180° semicircle', () => {
    assert.equal(scoreToNeedleDeg(0), 180)
    assert.equal(scoreToNeedleDeg(50), 90)
    assert.equal(scoreToNeedleDeg(100), 0)
  })

  it('maps σ on a 0–60 scale', () => {
    assert.equal(valueToNeedleDeg(0, LB_SIGMA_SCALE), 180)
    assert.equal(valueToNeedleDeg(30, LB_SIGMA_SCALE), 90)
    assert.equal(valueToNeedleDeg(60, LB_SIGMA_SCALE), 0)
  })

  it('classifies red / amber / ok zones', () => {
    assert.equal(classifyLoadBalance(42, 10), 'red')
    assert.equal(classifyLoadBalance(69.9, 5), 'red')
    assert.equal(classifyLoadBalance(70, 35), 'amber')
    assert.equal(classifyLoadBalance(90, 12), 'ok')
  })

  it('classifies σ zones independently', () => {
    assert.equal(classifySigma(12), 'ok')
    assert.equal(classifySigma(35), 'amber')
    assert.equal(classifySigma(55), 'red')
  })

  it('keeps needle tip inside the arc hollow', () => {
    for (const score of [0, 25, 50, 75, 100]) {
      const tip = needleTipPoint(score)
      assert.ok(tip.y <= LB_GAUGE.cy + 0.01)
      assert.ok(tip.y >= LB_GAUGE.cy - LB_GAUGE.needleLen - 0.01)
    }
  })

  it('builds semicircle and score arc paths', () => {
    assert.match(semicirclePath(LB_GAUGE.cx, LB_GAUGE.cy, LB_GAUGE.rTrack), /^M /)
    assert.match(scoreArcPath(72), /^M /)
  })

  it('renders dual Score + σ gauges in SVG', () => {
    const svg = loadBalanceGaugeSvg({
      score: 82,
      gini: 0.18,
      stddev: 12,
      zone: 'ok',
    })
    assert.match(svg, /Load Balance Score/)
    assert.match(svg, /Std Deviation/)
    assert.match(svg, /12\.0%/)
    assert.match(svg, /class="lb-value-arc" pathLength="100"/)
    assert.match(svg, /class="lb-needle" style="transform-origin:70px 88px"/)
    assert.doesNotMatch(svg, /system-ui/)
  })

  it('keeps the captions inside the picture', () => {
    const svg = loadBalanceGaugeSvg({ score: 85, gini: 0.15, stddev: 12 })
    const texts = [...svg.matchAll(/<text x="([\d.]+)" y="([\d.]+)"[^>]*font-size="(\d+)"[^>]*>([^<]*)<\/text>/g)]
      .map(([, x, y, size, text]) => ({ x: Number(x), y: Number(y), size: Number(size), text }))
    assert.deepEqual(texts.filter(t => t.x === 70 && t.y > 88).map(t => [t.y, t.text]),
      [[104, '100 = evenly distributed'], [115, '0 = highly uneven']])
    // About half the font size per character; the old caption needed 174 units.
    for (const { x, size, text } of texts) {
      const half = text.length * size * 0.45 / 2
      assert.ok(x - half >= 0 && x + half <= 300, text)
    }
  })

  it('alerts Unbalanced in red zone SVG', () => {
    const svg = loadBalanceGaugeSvg({
      score: 42,
      gini: 0.58,
      stddev: 20,
      zone: 'red',
    })
    assert.match(svg, /Unbalanced/)
    assert.match(svg, /class="lb-chip-text-red"/)
    assert.match(svg, /class="lb-value-red"/)
    assert.doesNotMatch(svg, /σ &gt; 30%/)
  })

  it('shows σ chip in amber zone SVG', () => {
    const svg = loadBalanceGaugeSvg({
      score: 80,
      gini: 0.2,
      stddev: 35.2,
      zone: 'amber',
    })
    assert.match(svg, /σ &gt; 30%/)
    assert.doesNotMatch(svg, /Unbalanced/)
  })

  it('embeds dual gauges as theme-aware inline SVG for HTML export, not a data-URI img', () => {
    const html = loadBalanceGaugeHtml({
      score: 82,
      gini: 0.18,
      stddev: 12,
      zone: 'ok',
    }, { width: 300 })
    assert.doesNotMatch(html, /<img /)
    assert.doesNotMatch(html, /data:image\/svg/)
    assert.match(html, /<svg /)
    assert.match(html, /class="lb-gauge-svg theme-aware-svg"/)
    assert.match(html, /class="lb-value-ok"/)
  })
})
