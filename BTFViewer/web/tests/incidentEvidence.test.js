import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { incidentOverlayTimes, mergeIncidentOverlayTimes } from '../src/utils/incidentOverlay.js'
import { detectTimelineAnomalies } from '../src/utils/uxExplore.js'
import { buildEvidencePackZip } from '../src/utils/evidencePack.js'

describe('incidentOverlay', () => {
  it('merges findings then anomaly starts without duplicates', () => {
    const times = mergeIncidentOverlayTimes(
      [{ start: 100 }, { jump_ns: 100 }, { start: 200 }],
      [50, 100],
      { includeAnomalies: true, limit: 10 },
    )
    assert.deepEqual(times, [50, 100, 200])
  })

  it('can skip anomalies', () => {
    const times = mergeIncidentOverlayTimes(
      [{ start: 200 }],
      [50],
      { includeAnomalies: false },
    )
    assert.deepEqual(times, [50])
  })

  // The same case as tests/test_ux_explore.py.
  it('marks the reported slices and gaps and the anomalies, not the first events', () => {
    const ev = (kind, task, start, duration) => ({
      kind, task, mk: task, start, stop: start + duration, duration, jump_ns: start, core: 'Core_0',
    })
    // Ordinary slices, one long slice and one long gap of A[1]; B[2] is longer
    // still, but no finding names it first.
    const evs = Array.from({ length: 300 }, (_, i) => ev('exec', 'A[1]', i * 1000, 10))
    evs.push(ev('exec', 'A[1]', 500_100, 90), ev('block', 'A[1]', 400_000, 700),
      ev('exec', 'B[2]', 600_000, 5000))
    const findings = [
      { id: 'exec_max', title: 'Largest execution-time maxima', text: 'Longest observed slices: A[1] (Max 90), B[2] (Max 80)' },
      { id: 'blocking', title: 'Off-CPU', text: 'A[1] (n=1, Max 700)' },
      { id: 'exec_max', title: 'Timed', text: 'A[1] at jump:77' },
      { id: 'top_cpu', title: 'Highest CPU consumers', text: 'B[2] (99%)' },
      { id: 'exec_max', title: 'Gone', text: 'C[3] (Max 1)' },
      'not a finding',
    ]
    const times = incidentOverlayTimes(findings, evs)
    assert.deepEqual(times.slice(0, 3), [77, 500_100, 400_000])
    const anomalies = detectTimelineAnomalies(evs).map(e => e.jump_ns)
    assert.deepEqual(new Set(times), new Set([...times.slice(0, 3), ...anomalies]))
    assert.ok(times.includes(600_000))
    assert.ok(!times.includes(0), 'the first slices are ordinary: they used to be marked')
    assert.deepEqual(incidentOverlayTimes([], []), [])
    assert.deepEqual(incidentOverlayTimes(null, null), [])
    const waits = [{ waiter: 'A[1]', object: 'm', start: 42, duration: 9, jump_ns: 42 }]
    assert.deepEqual(incidentOverlayTimes([], [], waits), [42])
  })
})

describe('evidencePack', () => {
  it('builds a zip blob with findings and session', () => {
    const { filename, blob } = buildEvidencePackZip({
      baseName: 'demo',
      findingsText: 'Analysis Findings\n',
      sessionJson: '{"v":1}',
    })
    assert.match(filename, /^demo-evidence-.*\.zip$/)
    assert.ok(blob.size > 20)
  })
})
