import assert from 'node:assert/strict'
import { it } from 'node:test'
import { readFileSync } from 'node:fs'

it('make dist-clean keeps the lock file that the next build needs', () => {
  const makefile = readFileSync(new URL('../Makefile', import.meta.url), 'utf8')
  const recipe = makefile.match(/^dist-clean:.*\r?\n((?:\t.*(?:\r?\n|$))+)/m)?.[1]
  assert.match(recipe, /node_modules/)
  assert.doesNotMatch(recipe, /package-lock/)
})
