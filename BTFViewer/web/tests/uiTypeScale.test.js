import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, it } from 'node:test'

// Settings → UI font size only works if component text derives from
// --ui-font-size. These guards keep fixed px font sizes from creeping back.
const SRC = join(dirname(fileURLToPath(import.meta.url)), '../src')
const TOKENS = ['--type-micro', '--type-meta', '--type-body', '--type-section',
  '--type-lg', '--type-xl', '--type-title', '--type-display']

// Tiny sort/expand arrow glyphs are icons, not text.
const ALLOWED_FIXED = new Set([
  'components/ColumnHeaderRow.vue .expand-arrow',
  'components/CorridorInspectorDialog.vue .ci-tree-head .sort-desc::after',
  'components/StatisticsPanel.vue .stats-table th.sort-desc::after',
  'components/TraceCompareDialog.vue .compare-table th.sort-desc::after',
])

function vueFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e => {
    const p = join(dir, e.name)
    if (e.isDirectory()) return vueFiles(p)
    return e.name.endsWith('.vue') ? [p] : []
  })
}

function styleBlocks(text) {
  return [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map(m => m[1])
}

describe('UI type scale', () => {
  it('defines every type token from --ui-font-size', () => {
    const app = readFileSync(join(SRC, 'App.vue'), 'utf8')
    for (const t of TOKENS) {
      const m = app.match(new RegExp(`${t}:\\s*([^;]+);`))
      assert.ok(m, `${t} is not defined`)
      assert.match(m[1], /--ui-font-size/, `${t} must derive from --ui-font-size`)
    }
    assert.match(app, /--type-micro:\s*max\(10px,/, '--type-micro keeps the 10px floor')
  })

  it('component styles use type tokens, not fixed px font sizes', () => {
    const offenders = []
    for (const file of vueFiles(SRC)) {
      const rel = relative(SRC, file)
      for (const css of styleBlocks(readFileSync(file, 'utf8'))) {
        for (const rule of css.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
          const sel = rule[1].trim().split('\n').pop().trim()
          for (const d of rule[2].matchAll(/font-size\s*:\s*(\d+(?:\.\d+)?)px/g)) {
            if (!ALLOWED_FIXED.has(`${rel} ${sel}`)) offenders.push(`${rel} ${sel}: ${d[1]}px`)
          }
        }
      }
    }
    assert.deepEqual(offenders, [])
  })
})
