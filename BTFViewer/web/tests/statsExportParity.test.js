import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

const stats = readFileSync(new URL('../src/components/StatisticsPanel.vue', import.meta.url), 'utf8')

describe('mutex/queue export parity with desktop', () => {
  it('exports HTML only (CSV is per-table inside the HTML report)', () => {
    assert.match(stats, /Export HTML/)
    assert.match(stats, /@click="exportHtml"/)
    assert.doesNotMatch(stats, /Export CSV/)
    assert.doesNotMatch(stats, /function exportCsv\b/)
  })

  it('HTML mutex and queue summaries include Bounces + Bounce % + A7 columns', () => {
    assert.match(stats, /<th>Bounces<\/th><th>Bounce %<\/th><th>Avg hold<\/th><th>p95 hold<\/th><th>p99 hold<\/th><th>Overlap<\/th><th>MaxNest<\/th><th>Status<\/th>/)
    assert.match(stats, /<th>Issues<\/th><th>Bounces<\/th><th>Bounce %<\/th><th>Avg hold<\/th>/)
    assert.match(stats, /row\.bounceCount/)
    assert.match(stats, /syncBouncePctCell/)
    assert.match(stats, /row\.waiters/)
    assert.match(stats, /row\.p95Hold/)
  })

  it('Export HTML offers an Anonymize toggle (desktop `report --anonymize` parity)', () => {
    assert.match(stats, /const exportAnon = ref\(/)
    assert.match(stats, /aiRedactTaskNames/)
    // The panel's check box and the Export dialog's both cover the whole report.
    assert.match(stats, /const anon = anonymize \|\| exportAnon\.value\n/)
    assert.match(stats, /setReportTaskNameReplacer\(anon \? reportTextAnonymizer\(traceTaskAliasMap\(props\.trace\)\) : null\)/)
    assert.match(stats, /finally \{\s*setReportTaskNameReplacer\(null\)/)
    assert.equal(stats.match(/exportAnon\.value/g).length, 1)
    assert.match(stats, /class="stats-export-anon"/)
  })

  it('no longer offers a panel-level Export JSON button', () => {
    assert.doesNotMatch(stats, /Export JSON/)
    assert.doesNotMatch(stats, /exportJson/)
    assert.doesNotMatch(stats, /function buildStatsJson\(/)
    assert.doesNotMatch(stats, /stats_export_json/)
  })

  it('scroll tail stays 0 at rest unless pin-scroll (desktop lockstep)', () => {
    assert.match(stats, /let scrollTailPinActive = false/)
    assert.match(stats, /function updateScrollTailHeight\(forPin = false\)/)
    assert.match(stats, /updateScrollTailHeight\(true\)/)
    assert.match(stats, /clearScrollTailPin\(\)/)
    assert.doesNotMatch(
      stats,
      /await nextTick\(\)\s*\n\s*updateScrollTailHeight\(\)\s*\n\s*await scrollDemoSectionIntoView/,
    )
  })
})
