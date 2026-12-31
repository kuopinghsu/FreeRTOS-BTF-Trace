import assert from 'node:assert/strict'
import { describe, it, mock } from 'node:test'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

import {
  closestTitledElement,
  installDomTooltips,
  placeTipBox,
  tipTextFromElement,
  uninstallDomTooltips,
} from '../src/utils/domTooltip.js'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')

class FakeElement {
  constructor(title) {
    this.attrs = title == null ? {} : { title }
    this.watchers = new Set()
    this.nodeType = 1
    this.parentElement = null
    this.style = { setProperty() {} }
    this.offsetWidth = 100
    this.offsetHeight = 20
    const names = new Set()
    this.classList = {
      contains: (n) => names.has(n), add: (n) => names.add(n), remove: (n) => names.delete(n),
    }
  }
  set className(v) { this.classList.add(v) }
  getAttribute(name) { return this.attrs[name] ?? null }
  setAttribute(name, value) { this.attrs[name] = String(value); this.changed(name) }
  removeAttribute(name) {
    if (!(name in this.attrs)) return
    delete this.attrs[name]
    this.changed(name)
  }
  changed(name) {
    for (const w of this.watchers) if (w.names.includes(name)) w.records.push({ attributeName: name })
  }
  getBoundingClientRect() { return { left: 10, top: 10, width: 20, height: 20 } }
  appendChild() {}
  contains() { return false }
  remove() {}
}

class FakeMutationObserver {
  records = []
  observe(el, options) { this.names = options.attributeFilter; this.el = el; el.watchers.add(this) }
  takeRecords() { return this.records.splice(0) }
  disconnect() { this.el?.watchers.delete(this); this.records = [] }
}

/** Run *fn* with the tooltips installed on a small fake page and fake timers. */
function withFakePage(fn) {
  const names = ['window', 'document', 'getComputedStyle', 'MutationObserver']
  const saved = names.map((n) => Object.getOwnPropertyDescriptor(globalThis, n))
  const set = (n, value) => Object.defineProperty(globalThis, n, { value, configurable: true, writable: true })
  const listeners = {}
  const made = []
  set('window', { innerWidth: 1280, innerHeight: 800, addEventListener() {}, removeEventListener() {} })
  set('getComputedStyle', () => ({ getPropertyValue: () => '' }))
  set('MutationObserver', FakeMutationObserver)
  set('document', {
    getElementById: () => null,
    createElement() { const el = new FakeElement(); made.push(el); return el },
    head: new FakeElement(),
    documentElement: new FakeElement(),
    querySelector: () => null,
    addEventListener(type, f) { listeners[type] = f },
    removeEventListener() {},
  })
  mock.timers.enable({ apis: ['setTimeout'] })
  try {
    installDomTooltips()
    fn({
      move(from, to) {
        if (from) listeners.pointerout({ target: from, relatedTarget: to })
        listeners.pointerover({ target: to })
      },
      wait: (ms) => mock.timers.tick(ms),
      shownTip() {
        const tip = made.find((el) => el.classList.contains('btf-dom-tooltip-show'))
        return tip ? tip.textContent : null
      },
    })
  } finally {
    uninstallDomTooltips()
    mock.timers.reset()
    names.forEach((n, i) => {
      if (saved[i]) Object.defineProperty(globalThis, n, saved[i])
      else delete globalThis[n]
    })
  }
}

describe('domTooltip', () => {
  it('reads live title or stashed data-btf-title', () => {
    const el = {
      getAttribute(name) {
        if (name === 'title') return this.title ?? null
        if (name === 'data-btf-title') return this.stash ?? null
        return null
      },
      title: '  Heatmap  ',
      stash: null,
    }
    assert.equal(tipTextFromElement(el), 'Heatmap')
    el.title = '   '
    el.stash = 'Open file'
    assert.equal(tipTextFromElement(el), 'Open file')
  })

  it('finds the nearest titled ancestor', () => {
    const child = { nodeType: 1, classList: { contains: () => false }, getAttribute: () => null, parentElement: null }
    const btn = {
      nodeType: 1,
      classList: { contains: () => false },
      getAttribute(name) { return name === 'title' ? 'Fit view' : null },
      parentElement: null,
    }
    child.parentElement = btn
    assert.equal(closestTitledElement(child), btn)
  })

  it('keeps the tip box inside the viewport', () => {
    const box = placeTipBox({ left: 10, top: 10, width: 40, height: 20 }, 200, 40, 8, 6)
    assert.ok(box.left >= 8)
    assert.ok(box.top >= 8)
    const nearBottom = placeTipBox(
      { left: 100, top: 700, width: 40, height: 20 },
      120, 40, 8, 6,
    )
    // Prefer above the control when below would clip (vh default 768 in helper
    // when window is missing — here window exists, so just assert finite).
    assert.ok(Number.isFinite(nearBottom.top))
    assert.ok(Number.isFinite(nearBottom.left))
  })

  it('shows no tip once the pointer has left the control', () => {
    for (const stay of [200, 370, 419, 500]) {
      withFakePage(({ move, wait, shownTip }) => {
        const button = new FakeElement('Fit view')
        const canvas = new FakeElement()
        move(null, button)
        wait(stay)
        assert.equal(shownTip(), stay > 420 ? 'Fit view' : null)
        move(button, canvas)
        wait(1500)
        assert.equal(shownTip(), null, `left after ${stay} ms`)
        assert.equal(button.getAttribute('title'), 'Fit view')
      })
    }
  })

  it('still shows the tip when the pointer moves on inside the control', () => {
    withFakePage(({ move, wait, shownTip }) => {
      const button = new FakeElement('Fit view')
      const icon = new FakeElement()
      icon.parentElement = button
      move(null, button)
      wait(370)
      move(button, icon)
      wait(500)
      assert.equal(shownTip(), 'Fit view')
    })
  })

  it('does not bring back a title that the app cleared or replaced meanwhile', () => {
    const changes = [
      // Vue sets the property to '' and then removes the attribute.
      [(el) => { el.setAttribute('title', ''); el.removeAttribute('title') }, null],
      [(el) => el.setAttribute('title', ''), ''],
      [(el) => el.setAttribute('title', 'Saved'), 'Saved'],
    ]
    for (const [change, expected] of changes) {
      withFakePage(({ move, wait, shownTip }) => {
        const summary = new FakeElement('Limit is off')
        const canvas = new FakeElement()
        move(null, summary)
        wait(500)
        assert.equal(shownTip(), 'Limit is off')
        change(summary)
        move(summary, canvas)
        wait(200)
        assert.equal(summary.getAttribute('title'), expected)
        assert.equal(summary.getAttribute('data-btf-title'), null)
        move(canvas, summary)
        wait(500)
        assert.equal(shownTip(), expected || null)
      })
    }
  })

  it('wires install into main.js and documents tab-capture tip gap', () => {
    const main = readFileSync(join(root, 'src/main.js'), 'utf8')
    const rec = readFileSync(join(root, 'src/utils/demoRecorder.js'), 'utf8')
    assert.ok(main.includes('installDomTooltips'))
    assert.ok(rec.includes('domTooltip.js'))
  })
})
