import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, it } from 'node:test'

// One corner-radius scale (App.vue --app-r-*, lockstep with desktop
// config.py UI_RADIUS_*). Guards keep ad-hoc px radii from creeping back.
const SRC = join(dirname(fileURLToPath(import.meta.url)), '../src')
const SCALE = { xs: 3, sm: 4, md: 6, lg: 9, xl: 14, pill: 999 }

function vueFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e => {
    const p = join(dir, e.name)
    if (e.isDirectory()) return vueFiles(p)
    return e.name.endsWith('.vue') ? [p] : []
  })
}

describe('UI radius scale', () => {
  it('defines the scale in App.vue and matches desktop config.py', () => {
    const app = readFileSync(join(SRC, 'App.vue'), 'utf8')
    const cfg = readFileSync(join(SRC, '../../btf_viewer_pkg/config.py'), 'utf8')
    for (const [name, px] of Object.entries(SCALE)) {
      assert.match(app, new RegExp(`--app-r-${name}:\\s*${px}px;`), `--app-r-${name}`)
      assert.match(cfg, new RegExp(`^UI_RADIUS_${name.toUpperCase()} = ${px}$`, 'm'), `UI_RADIUS_${name.toUpperCase()}`)
    }
  })

  it('retires component-local radius tokens', () => {
    for (const file of vueFiles(SRC)) {
      const text = readFileSync(file, 'utf8')
      assert.doesNotMatch(text, /--radius-ctrl|--se-radius|--app-r-[12]\b/, relative(SRC, file))
    }
  })

  it('component styles use radius tokens, not px literals', () => {
    const offenders = []
    for (const file of vueFiles(SRC)) {
      const rel = relative(SRC, file)
      for (const m of readFileSync(file, 'utf8').matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const d of m[1].matchAll(/border(?:-[a-z]+-[a-z]+)?-radius\s*:\s*([^;}]+)/g)) {
          const px = d[1].replace(/var\([^)]*\)/g, '').match(/\b[1-9][\d.]*px/)
          if (px) offenders.push(`${rel}: ${d[0].trim()}`)
        }
      }
    }
    assert.deepEqual(offenders, [])
  })
})
