import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const src = f => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8')
const toolbar = src('components/Toolbar.vue')
const app = src('App.vue')

describe('the toolbar follows the state of the window', () => {
  it('takes the state of the Expand button from the cores of the timeline', () => {
    assert.doesNotMatch(toolbar, /coresExpanded = ref/)
    assert.match(toolbar, /if \(props\.coresExpanded\) emit\('collapseAll'\)\n\s*else emit\('expandAll'\)/)
    assert.match(src('components/TimelinePanel.vue'), /watch\(allCoresExpanded, v => emit\('coresExpandedChange', v\), \{ immediate: true \}\)/)
    assert.match(app, /@cores-expanded-change="coresExpanded = \$event"/)
    assert.match(app, /:cores-expanded="coresExpanded"/)
  })

  it('makes room when a badge appears', () => {
    const watched = toolbar.match(/watch\(\n\s*\(\) => \[([\s\S]*?)\n\s*\],\n\s*queueRecompute/)[1]
    for (const p of ['limitOn', 'filterActive', 'loading']) assert.match(watched, new RegExp(`props\\.${p},`))
  })

  it('opens every chosen trace, one after the other', () => {
    assert.match(toolbar, /emit\('trace-files', picked\.files\)/)
    assert.match(app, /@trace-files="onUserTraceFiles"/)
    assert.match(app, /async function onUserTraceFiles\(files\) \{\n\s*stopDemo\(\)\n\s*await loadTraceFiles\(files\)/)
  })
})

describe('Analysis Findings', () => {
  it('selects the finding it shows as soon as it opens', () => {
    const dialog = src('components/AnalysisFindingsDialog.vue')
    assert.match(dialog, /watch\(displayFindings, \(items\) => \{[^}]*\}, \{ immediate: true \}\)/)
  })
})

describe('Snapshot Editor', () => {
  it('puts a typed label into its shape before the shapes change places', () => {
    const editor = src('components/SnapshotEditor.vue')
    for (const f of ['reorder(to)', 'duplicateSelected()']) {
      const body = editor.slice(editor.indexOf(`function ${f} {`))
      const commit = body.indexOf('commitText()')
      assert.ok(commit > 0 && commit < body.indexOf('selectedIdx.value'), f)
    }
  })
})
