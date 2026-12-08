import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, it } from 'node:test'

// One spacing scale (App.vue --sp-*, lockstep with desktop config.py UI_SP_*).
// 0/1px hairlines, negative offsets and layout sizes above 32px stay literal.
const SRC = join(dirname(fileURLToPath(import.meta.url)), '../src')
const SCALE = { '0h': 2, 1: 4, '1h': 6, 2: 8, '2h': 10, 3: 12, 4: 16, '4h': 20, 5: 24, 6: 32 }
const PROP = /(?<![\w-])((?:padding|margin|scroll-padding|scroll-margin)(?:-(?:top|right|bottom|left|inline|block)(?:-(?:start|end))?)?|(?:row-|column-)?gap)\s*:\s*([^;}\n]+)/g

function vueFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e => {
    const p = join(dir, e.name)
    if (e.isDirectory()) return vueFiles(p)
    return e.name.endsWith('.vue') ? [p] : []
  })
}

describe('UI spacing scale', () => {
  it('defines the scale in App.vue and matches desktop config.py', () => {
    const app = readFileSync(join(SRC, 'App.vue'), 'utf8')
    const cfg = readFileSync(join(SRC, '../../btf_viewer_pkg/config.py'), 'utf8')
    for (const [name, px] of Object.entries(SCALE)) {
      assert.match(app, new RegExp(`--sp-${name}:\\s*${px}px;`), `--sp-${name}`)
      assert.match(cfg, new RegExp(`^UI_SP_${String(name).toUpperCase()} = ${px}$`, 'm'), `UI_SP_${name}`)
    }
  })

  it('component padding, margin and gap use --sp-* tokens', () => {
    const offenders = []
    for (const file of vueFiles(SRC)) {
      const rel = relative(SRC, file)
      for (const m of readFileSync(file, 'utf8').matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const d of m[1].matchAll(PROP)) {
          if (/calc\(|clamp\(|min\(|max\(/.test(d[2])) continue
          for (const px of d[2].replace(/var\([^)]*\)/g, '').matchAll(/(?<![\w.-])(\d+(?:\.\d+)?)px/g)) {
            const n = Number(px[1])
            if (n > 1 && n <= 32) offenders.push(`${rel}: ${d[0].trim()}`)
          }
        }
      }
    }
    assert.deepEqual(offenders, [])
  })

  it('token uses carry no stale px fallbacks', () => {
    for (const file of vueFiles(SRC)) {
      assert.doesNotMatch(readFileSync(file, 'utf8'), /var\(--sp-[0-9h]+,/, relative(SRC, file))
    }
  })
})
