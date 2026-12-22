import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const app = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8')
const from = app.indexOf('function onGlobalKeydown(e) {')
const keys = app.slice(from, app.indexOf('\n}\n', from))

describe('Migration & Corridor Inspector: Escape', () => {
  it('closes it from its task filter too, before the typing guard', () => {
    const rule = keys.indexOf("e.target?.closest?.('.ci-dialog')")
    const guard = keys.indexOf('if (isTypingTarget(e.target)) return')
    assert.ok(rule > 0 && guard > 0)
    assert.ok(rule < guard, 'fields in the Inspector must not swallow Escape')
  })

  it('leaves it open when an open list took the key', () => {
    assert.match(keys, /if \(!e\.defaultPrevented\) onInspectorClose\(\)/)
  })
})
