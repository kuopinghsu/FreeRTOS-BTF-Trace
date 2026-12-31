import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import {
  STATS_CATEGORY_BADGE_COLORS,
  STATS_PINNABLE_SECTIONS,
  STATS_SECTION_CATEGORIES,
  STATS_SECTION_CATEGORY,
  STATS_SECTION_ORDER_VERSION,
  STATS_SECTION_TITLES,
  defaultSectionCollapsed,
  defaultStatsPresentation,
  findStatsSections,
  mergeSectionCollapsed,
  moveStatsSection,
  normalizeStatsPins,
  normalizeStatsSectionOrder,
  resolveStatsSectionId,
  statsCategoryBadgeColors,
  statsSectionOrderFromSettings,
  statsSectionTitle,
  statsTraceIsSmpActive,
  toggleStatsPin,
} from '../src/utils/statsPins.js'
import { loadSettings, saveSettings } from '../src/utils/settingsStore.js'

describe('statsPins', () => {
  it('normalizes and dedupes', () => {
    assert.deepEqual(normalizeStatsPins('cores,bogus,tasks,cores'), ['cores', 'tasks'])
    assert.deepEqual(normalizeStatsPins(['tags', 'tags', '']), ['tags'])
    assert.deepEqual(normalizeStatsPins(null), [])
  })

  it('toggles pins', () => {
    assert.deepEqual(toggleStatsPin([], 'cores'), ['cores'])
    assert.deepEqual(toggleStatsPin(['cores', 'tasks'], 'cores'), ['tasks'])
    assert.deepEqual(toggleStatsPin(['cores'], 'nope'), ['cores'])
  })

  it('catalogue is OVERVIEW-first with categories', () => {
    for (const sid of ['cores', 'tasks', 'tags', 'migrations', 'affinity',
      'period', 'task_core', 'wait_owner', 'task_health',
      'response', 'crit_path', 'jitter', 'distrib', 'patterns',
      'preempt_matrix', 'mutex_block', 'core_time']) {
      assert.ok(STATS_PINNABLE_SECTIONS.includes(sid), sid)
      assert.ok(STATS_SECTION_CATEGORY[sid], sid)
    }
    assert.deepEqual(STATS_PINNABLE_SECTIONS.slice(0, 9), [
      'cores', 'health', 'task_health',
      'anomalies', 'worst', 'patterns',
      'response', 'exec', 'dispatch',
    ])
    assert.deepEqual([...STATS_SECTION_CATEGORIES], [
      'OVERVIEW', 'TRIAGE', 'TIMING', 'SCHED', 'SYNC', 'DETAIL',
    ])
    assert.equal(STATS_SECTION_CATEGORY.cores, 'OVERVIEW')
    assert.equal(STATS_SECTION_CATEGORY.anomalies, 'TRIAGE')
    assert.equal(STATS_SECTION_CATEGORY.response, 'TIMING')
    assert.equal(STATS_SECTION_CATEGORY.migrations, 'SCHED')
    assert.equal(STATS_SECTION_CATEGORY.sync, 'SYNC')
    assert.equal(STATS_SECTION_CATEGORY.tasks, 'DETAIL')
  })

  it('factory defaults are all collapsed', () => {
    const flags = defaultSectionCollapsed()
    assert.equal(flags.cores, true)
    assert.equal(flags.health, true)
    assert.equal(flags.exec, true)
    assert.ok(Object.values(flags).every(Boolean))
    assert.equal(mergeSectionCollapsed({ exec: false }).exec, false)
    assert.equal(mergeSectionCollapsed({ exec: false }).health, true)
  })

  it('SMP-active presentation pins Core Utilization only', () => {
    const uni = {
      coreNames: ['Core_0', 'Core_1', 'Core_2'],
      coreUtilPct: { Core_0: 40, Core_1: 0, Core_2: 0 },
    }
    assert.equal(statsTraceIsSmpActive(uni), false)
    const { pins: p0, collapsed: c0 } = defaultStatsPresentation(uni)
    assert.deepEqual(p0, [])
    assert.equal(c0.cores, true)

    const smp = {
      coreNames: ['Core_0', 'Core_1'],
      coreUtilPct: { Core_0: 40, Core_1: 12 },
    }
    assert.equal(statsTraceIsSmpActive(smp), true)
    const { pins, collapsed } = defaultStatsPresentation(smp)
    assert.deepEqual(pins, ['cores'])
    assert.equal(collapsed.cores, false)
    assert.ok(Object.entries(collapsed).every(([sid, v]) => sid === 'cores' || v === true))
  })

  it('category badge palette covers all categories with soft tints', () => {
    assert.deepEqual(
      Object.keys(STATS_CATEGORY_BADGE_COLORS).sort(),
      [...STATS_SECTION_CATEGORIES].sort(),
    )
    for (const cat of STATS_SECTION_CATEGORIES) {
      for (const dark of [true, false]) {
        const { bg, fg, border } = statsCategoryBadgeColors(cat, dark)
        assert.match(bg, /^#[0-9A-Fa-f]{6}$/)
        assert.match(fg, /^#[0-9A-Fa-f]{6}$/)
        assert.match(border, /^#[0-9A-Fa-f]{6}$/)
        assert.notEqual(bg.toUpperCase(), fg.toUpperCase())
      }
    }
    assert.deepEqual(statsCategoryBadgeColors('TRIAGE', false), {
      bg: '#F7EDD7', fg: '#8A641F', border: '#DFC68E',
    })
    assert.deepEqual(statsCategoryBadgeColors('TIMING', true), {
      bg: '#243449', fg: '#A9C5E8', border: '#47658A',
    })
  })

  it('section order: loading heals catalogue with IDs tacked on at the end', () => {
    const cat = [...STATS_PINNABLE_SECTIONS]
    const stale = [...cat.slice(0, 22), ...cat.slice(24), ...cat.slice(22, 24)]
    assert.notDeepEqual(stale, cat)
    assert.deepEqual(statsSectionOrderFromSettings(stale), cat)
    // One saved by this version is what the user chose.
    assert.deepEqual(statsSectionOrderFromSettings(stale, STATS_SECTION_ORDER_VERSION), stale)
    const far = [cat[7], ...cat.filter((_, i) => i !== 7)]
    assert.deepEqual(statsSectionOrderFromSettings(far), far)
    assert.deepEqual(statsSectionOrderFromSettings(undefined), cat)
  })

  it('section order: a dropped section takes the place of the target', () => {
    const cat = [...STATS_PINNABLE_SECTIONS]
    cat.forEach((src, i) => cat.forEach((dst, j) => {
      const moved = moveStatsSection(cat, src, dst)
      assert.equal(moved.indexOf(src), j, `${src} to ${dst}`)
      assert.deepEqual(normalizeStatsSectionOrder(moved), moved)
      assert.deepEqual(moved.filter(sid => sid !== src), cat.filter((_, k) => k !== i))
    }))
  })

  it('section order: a section dragged to the end is there after a reload', () => {
    const cat = [...STATS_PINNABLE_SECTIONS]
    const store = new Map()
    const before = globalThis.localStorage
    globalThis.localStorage = {
      getItem: k => store.get(k) ?? null,
      setItem: (k, v) => { store.set(k, v) },
    }
    try {
      const dragged = moveStatsSection(cat, 'exec', cat.at(-1))
      saveSettings({ ...loadSettings(), statsSectionOrder: dragged })
      assert.deepEqual(loadSettings().statsSectionOrder, dragged)

      // The settings of an older version, and then a change of something else.
      const [key] = store.keys()
      const old = JSON.parse(store.get(key))
      delete old.statsSectionOrderVersion
      old.statsSectionOrder = [...cat.slice(0, 22), ...cat.slice(24), ...cat.slice(22, 24)]
      store.set(key, JSON.stringify(old))
      const settings = loadSettings()
      assert.deepEqual(settings.statsSectionOrder, cat)
      saveSettings({ ...settings, darkMode: !settings.darkMode })
      assert.deepEqual(loadSettings().statsSectionOrder, cat)
    } finally {
      if (before === undefined) delete globalThis.localStorage
      else globalThis.localStorage = before
    }
  })

  it('section order: splices a missing section into its group', () => {
    const cat = [...STATS_PINNABLE_SECTIONS]
    const older = cat.filter((_, i) => i !== 10)
    assert.deepEqual(normalizeStatsSectionOrder(older), cat)
  })

  it('section order: keeps a deliberately dragged order', () => {
    const cat = [...STATS_PINNABLE_SECTIONS]
    const dragged = [cat[7], ...cat.filter((_, i) => i !== 7)]
    assert.deepEqual(normalizeStatsSectionOrder(dragged), dragged)
  })

  it('section order: partial list still fills the catalogue', () => {
    const out = normalizeStatsSectionOrder('tags,cores')
    assert.deepEqual(out.slice(0, 2), ['tags', 'cores'])
    assert.equal(out.length, STATS_PINNABLE_SECTIONS.length)
    assert.deepEqual([...out].sort(), [...STATS_PINNABLE_SECTIONS].sort())
  })

  it('STATS_SECTION_TITLES covers every pinnable section', () => {
    assert.equal(
      Object.keys(STATS_SECTION_TITLES).length,
      STATS_PINNABLE_SECTIONS.length,
    )
    for (const sid of STATS_PINNABLE_SECTIONS) {
      assert.ok(STATS_SECTION_TITLES[sid], sid)
      assert.equal(statsSectionTitle(sid), STATS_SECTION_TITLES[sid])
    }
    assert.equal(STATS_SECTION_TITLES.ready_gap, 'Ready-Gap (Starvation)')
    assert.equal(
      STATS_SECTION_TITLES.sync_level,
      'Queue Backlog / Semaphore Level',
    )
  })

  it('findStatsSections matches title substrings', () => {
    const hits = findStatsSections('starvation')
    assert.ok(hits.some(h => h.id === 'ready_gap'))
    assert.deepEqual(findStatsSections(''), [])
  })

  it('resolveStatsSectionId maps titles / hrefs / loose spellings to ids', () => {
    for (const [raw, want] of [
      ['ready_gap', 'ready_gap'],
      ['Ready-Gap (Starvation)', 'ready_gap'],
      ['ready-gap', 'ready_gap'],
      ['ready gap', 'ready_gap'],
      ['Starvation', 'ready_gap'],
      ['btfstats:section/ready_gap', 'ready_gap'],
      ['stats-section:activation', 'activation'],
      ['Fitted Periodic Deviation', 'activation'],
      ['Mutex Blocking', 'mutex_block'],
      ['no such section', ''],
      ['TIMING', ''],
      ['', ''],
    ]) {
      assert.equal(resolveStatsSectionId(raw), want, raw)
    }
  })
})
